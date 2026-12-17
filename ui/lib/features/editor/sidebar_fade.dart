import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../../core/widgets.dart';

const double _sidebarEdgeFadeExtent = 24.0;

/// Expose la géométrie et le défilement du viewport scrollable aux pilules
/// qui doivent s'estomper au passage des bords haut/bas.
class SidebarFadeScope extends InheritedWidget {
  const SidebarFadeScope({
    super.key,
    required this.viewportKey,
    required this.controller,
    required super.child,
  });

  final GlobalKey viewportKey;
  final ScrollController controller;

  static SidebarFadeScope? maybeOf(BuildContext context) =>
      context.dependOnInheritedWidgetOfExactType<SidebarFadeScope>();

  @override
  bool updateShouldNotify(covariant SidebarFadeScope oldWidget) => false;
}

/// Enveloppe une pilule scrollable et calcule son fondu progressif par
/// rapport aux bords du viewport, à partir de sa position réelle à l'écran.
class FadingPill extends StatefulWidget {
  const FadingPill({super.key, required this.builder});

  final Widget Function(
    BuildContext context,
    GlassFadeMask? mask,
    double blurFactor,
  )
  builder;

  @override
  State<FadingPill> createState() => _FadingPillState();
}

class _FadingPillState extends State<FadingPill> {
  final GlobalKey _itemKey = GlobalKey();
  SidebarFadeScope? _scope;
  ScrollController? _controller;
  GlassFadeMask? _mask;
  double _blurFactor = 1.0;
  bool _measureScheduled = false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final scope = SidebarFadeScope.maybeOf(context);
    if (!identical(scope, _scope)) {
      _controller?.removeListener(_onScroll);
      _scope = scope;
      _controller = scope?.controller;
      _controller?.addListener(_onScroll);
    }
    _scheduleMeasure();
  }

  @override
  void didUpdateWidget(covariant FadingPill oldWidget) {
    super.didUpdateWidget(oldWidget);
    _scheduleMeasure();
  }

  void _onScroll() => _scheduleMeasure();

  void _scheduleMeasure() {
    if (_measureScheduled) return;
    _measureScheduled = true;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      _measureScheduled = false;
      if (!mounted) return;
      _measure();
    });
  }

  void _measure() {
    final scope = _scope;
    final viewportBox =
        scope?.viewportKey.currentContext?.findRenderObject() as RenderBox?;
    final itemBox = _itemKey.currentContext?.findRenderObject() as RenderBox?;
    if (viewportBox == null ||
        itemBox == null ||
        !viewportBox.hasSize ||
        !itemBox.hasSize ||
        viewportBox.size.height <= 0 ||
        itemBox.size.height <= 0) {
      return;
    }
    final height = itemBox.size.height;
    final viewportHeight = viewportBox.size.height;
    final top = itemBox.localToGlobal(Offset.zero, ancestor: viewportBox).dy;
    const fade = _sidebarEdgeFadeExtent;

    double alphaAt(double viewportY) {
      var alpha = 1.0;
      if (viewportY < fade) {
        alpha *= (viewportY / fade).clamp(0.0, 1.0);
      }
      final fromBottom = viewportHeight - viewportY;
      if (fromBottom < fade) {
        alpha *= (fromBottom / fade).clamp(0.0, 1.0);
      }
      return alpha.clamp(0.0, 1.0);
    }

    final points = <double>{0.0, height};
    for (final y in [0.0, fade, viewportHeight - fade, viewportHeight]) {
      final local = y - top;
      if (local > 0 && local < height) points.add(local);
    }
    final sorted = points.toList()..sort();
    final alphas = [for (final local in sorted) alphaAt(top + local)];
    final hasFade = alphas.any((a) => a < 0.999);

    GlassFadeMask? mask;
    var blurFactor = 1.0;
    if (hasFade) {
      mask = GlassFadeMask(
        colors: [for (final a in alphas) Colors.white.withValues(alpha: a)],
        stops: [for (final local in sorted) (local / height).clamp(0.0, 1.0)],
      );
      // Le flou ne peut pas être dégradé par pixel avec BackdropFilter :
      // on réduit son intensité selon l'alpha moyen de la pilule.
      var average = 0.0;
      const samples = 8;
      for (var i = 0; i < samples; i++) {
        average += alphaAt(top + height * (i + 0.5) / samples);
      }
      average /= samples;
      blurFactor = average <= 0.01 ? 0.0 : math.sqrt(average).clamp(0.0, 1.0);
    }

    final maskChanged = !_sameMask(_mask, mask);
    final blurChanged = (_blurFactor - blurFactor).abs() > 0.01;
    if (!maskChanged && !blurChanged) return;
    setState(() {
      _mask = mask;
      _blurFactor = blurFactor;
    });
  }

  bool _sameMask(GlassFadeMask? a, GlassFadeMask? b) {
    if (identical(a, b)) return true;
    if (a == null || b == null) return false;
    if (a.colors.length != b.colors.length) return false;
    for (var i = 0; i < a.colors.length; i++) {
      final ca = a.colors[i];
      final cb = b.colors[i];
      if ((ca.a - cb.a).abs() > 0.01) return false;
    }
    for (var i = 0; i < a.stops.length; i++) {
      if ((a.stops[i] - b.stops[i]).abs() > 0.001) return false;
    }
    return true;
  }

  @override
  void dispose() {
    _controller?.removeListener(_onScroll);
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return SizedBox(
      key: _itemKey,
      child: widget.builder(context, _mask, _blurFactor),
    );
  }
}
