import 'package:material_ui/material_ui.dart';

import '../domain/session.dart';

/// Construit un sous-arbre abonné à une [PixelitySession].
///
/// Contrairement à un `ListenableBuilder` brut, un `signature` peut être
/// fourni pour ne reconstruire que lorsque l'état pertinent change. Le
/// callback [onSessionChanged] est appelé avant chaque reconstruction
/// déclenchée.
class SessionListenableBuilder extends StatefulWidget {
  const SessionListenableBuilder({
    super.key,
    required this.session,
    required this.builder,
    this.signature,
    this.onSessionChanged,
  });

  final PixelitySession session;
  final Object? Function(PixelitySession session)? signature;
  final void Function(PixelitySession session)? onSessionChanged;
  final WidgetBuilder builder;

  @override
  State<SessionListenableBuilder> createState() =>
      _SessionListenableBuilderState();
}

class _SessionListenableBuilderState extends State<SessionListenableBuilder> {
  late Object? _signature;

  @override
  void initState() {
    super.initState();
    _signature = widget.signature?.call(widget.session);
    widget.session.addListener(_onSessionChanged);
  }

  @override
  void didUpdateWidget(covariant SessionListenableBuilder oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.session != widget.session) {
      oldWidget.session.removeListener(_onSessionChanged);
      widget.session.addListener(_onSessionChanged);
      _signature = widget.signature?.call(widget.session);
    } else if (oldWidget.signature != widget.signature) {
      _signature = widget.signature?.call(widget.session);
    }
  }

  @override
  void dispose() {
    widget.session.removeListener(_onSessionChanged);
    super.dispose();
  }

  void _onSessionChanged() {
    if (!mounted) return;
    final next = widget.signature?.call(widget.session);
    final changed = widget.signature == null || next != _signature;
    if (!changed) return;
    _signature = next;
    widget.onSessionChanged?.call(widget.session);
    setState(() {});
  }

  @override
  Widget build(BuildContext context) => widget.builder(context);
}
