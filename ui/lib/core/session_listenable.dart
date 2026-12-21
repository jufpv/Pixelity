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


/// Valeur dérivée d'une session, notifiée uniquement lorsque la sélection
/// change. Sert aux états d'écran qui ne doivent reconstruire que sur une
/// tranche précise de la session.
class SessionValueNotifier<T> extends ChangeNotifier {
  SessionValueNotifier({
    required PixelitySession session,
    required T Function(PixelitySession session) select,
  }) : _session = session,
       _select = select,
       _value = select(session) {
    _session.addListener(_onSessionChanged);
  }

  PixelitySession _session;
  final T Function(PixelitySession session) _select;
  T _value;

  T get value => _value;

  /// Change la session observée sans notifier (le widget appelant se
  /// reconstruit déjà dans `didUpdateWidget`).
  void updateSession(PixelitySession session) {
    if (identical(session, _session)) return;
    _session.removeListener(_onSessionChanged);
    _session = session;
    _value = _select(session);
    _session.addListener(_onSessionChanged);
  }

  void _onSessionChanged() {
    final next = _select(_session);
    if (next == _value) return;
    _value = next;
    notifyListeners();
  }

  @override
  void dispose() {
    _session.removeListener(_onSessionChanged);
    super.dispose();
  }
}
