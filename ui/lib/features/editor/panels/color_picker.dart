import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/foundation.dart' show ValueListenable;
import 'package:material_ui/material_ui.dart';

import '../../../core/format.dart';
import '../../../core/screen_sampler.dart';
import '../../../core/theme.dart';
import '../../../core/widgets.dart';

/// Dégradé circulaire de la roue de teinte : le rouge (0°) est en haut et la
/// teinte augmente dans le sens horaire, en phase avec le pointeur et la
/// conversion HSV utilisée par la roue.
SweepGradient colorWheelHueGradient() {
  const steps = 12;
  return SweepGradient(
    startAngle: -math.pi / 2,
    endAngle: 3 * math.pi / 2,
    colors: [
      for (var i = 0; i <= steps; i++)
        HSVColor.fromAHSV(1, (i * 360 / steps) % 360, 1, 1).toColor(),
    ],
  );
}

/// Modes de remplissage du sélecteur de couleur : couleur unie ou dégradé.
enum ColorPickerMode { solid, linear, radial, conic }

/// Arrêt d'un dégradé du sélecteur de couleur.
class ColorPickerGradientStop {
  const ColorPickerGradientStop({
    required this.offset,
    required this.colorArgb,
  });

  final double offset;
  final int colorArgb;
}

/// Dégradé produit par le sélecteur de couleur.
class ColorPickerGradient {
  const ColorPickerGradient({
    required this.mode,
    required this.stops,
    this.angleDegrees = 0,
  });

  final ColorPickerMode mode;
  final List<ColorPickerGradientStop> stops;

  /// Angle du dégradé en degrés (0° = gauche vers droite).
  final double angleDegrees;
}

/// Ouvre le sélecteur de couleur global dans une petite fenêtre flottante
/// déplaçable, sans fond assombri.
///
/// La couleur appartient à l'appelant (réglage `tool:<id>/color`, remplissage,
/// contour, style…) : le composant ne lit ni ne modifie aucune couleur
/// globale. Le mode dégradé (linéaire, radial ou angulaire) est signalé via
/// [onGradientChanged] lorsqu'un callback est fourni.
Future<void> showColorPicker(
  BuildContext context, {
  required String title,
  required int initialColor,
  required ValueChanged<int> onChanged,
  bool allowGradient = false,
  ColorPickerGradient? initialGradient,
  ValueChanged<ColorPickerGradient>? onGradientChanged,
  ValueChanged<bool>? onEyedropperSamplingChanged,
  ValueChanged<int>? onSelectedGradientStopChanged,
  Future<ColorPickerScreenSnapshot?> Function()? screenCapture,
}) {
  return showGeneralDialog<void>(
    context: context,
    barrierDismissible: true,
    barrierLabel: 'Couleurs',
    barrierColor: Colors.transparent,
    transitionDuration: const Duration(milliseconds: 160),
    pageBuilder: (dialogContext, _, _) => _FloatingColorPickerWindow(
      title: title,
      initialColor: initialColor,
      onChanged: onChanged,
      allowGradient: allowGradient,
      initialGradient: initialGradient,
      onGradientChanged: onGradientChanged,
      onEyedropperSamplingChanged: onEyedropperSamplingChanged,
      onSelectedGradientStopChanged: onSelectedGradientStopChanged,
      screenCapture: screenCapture,
      onClose: () => Navigator.of(dialogContext).pop(),
    ),
    transitionBuilder: (context, animation, _, child) {
      final curved = CurvedAnimation(
        parent: animation,
        curve: Curves.easeOutCubic,
        reverseCurve: Curves.easeInCubic,
      );
      return FadeTransition(
        opacity: curved,
        child: ScaleTransition(
          scale: Tween<double>(begin: 0.96, end: 1.0).animate(curved),
          child: child,
        ),
      );
    },
  );
}

/// Enveloppe déplaçable de la fenêtre de couleur : la fenêtre reste centrée à
/// l'ouverture puis suit le glissement de son en-tête, borné à l'écran.
class _FloatingColorPickerWindow extends StatefulWidget {
  const _FloatingColorPickerWindow({
    required this.title,
    required this.initialColor,
    required this.onChanged,
    required this.onClose,
    this.allowGradient = false,
    this.initialGradient,
    this.onGradientChanged,
    this.onEyedropperSamplingChanged,
    this.onSelectedGradientStopChanged,
    this.screenCapture,
  });

  final String title;
  final int initialColor;
  final ValueChanged<int> onChanged;
  final VoidCallback onClose;
  final bool allowGradient;
  final ColorPickerGradient? initialGradient;
  final ValueChanged<ColorPickerGradient>? onGradientChanged;
  final ValueChanged<bool>? onEyedropperSamplingChanged;
  final ValueChanged<int>? onSelectedGradientStopChanged;
  final Future<ColorPickerScreenSnapshot?> Function()? screenCapture;

  @override
  State<_FloatingColorPickerWindow> createState() =>
      _FloatingColorPickerWindowState();
}

class _FloatingColorPickerWindowState
    extends State<_FloatingColorPickerWindow> {
  final GlobalKey _panelKey = GlobalKey();
  final ValueNotifier<int?> _eyedropperColor = ValueNotifier<int?>(null);
  Offset _drag = Offset.zero;
  Offset _baseTopLeft = Offset.zero;
  bool _dragging = false;

  bool _sampling = false;
  int _samplingSession = 0;
  Offset _sampleGlobal = Offset.zero;
  ColorPickerScreenSnapshot? _snapshot;
  int? _sampledColor;

  @override
  void dispose() {
    if (_sampling) widget.onEyedropperSamplingChanged?.call(false);
    _samplingSession++;
    _snapshot?.dispose();
    _snapshot = null;
    _eyedropperColor.dispose();
    super.dispose();
  }

  void _handleEyedropperStart(Offset global) {
    if (_sampling) return;
    final session = ++_samplingSession;
    _snapshot?.dispose();
    setState(() {
      _sampling = true;
      _sampleGlobal = global;
      _snapshot = null;
      _sampledColor = null;
    });
    widget.onEyedropperSamplingChanged?.call(true);
    unawaited(_captureForEyedropper(session));
  }

  Future<void> _captureForEyedropper(int session) async {
    // Laisse une frame pour masquer le popup avant de capturer l'écran.
    await WidgetsBinding.instance.endOfFrame;
    if (!mounted || !_sampling || session != _samplingSession) return;
    final capture =
        widget.screenCapture ?? () => captureColorPickerScreen(context);
    ColorPickerScreenSnapshot? snapshot;
    try {
      snapshot = await capture();
    } catch (_) {
      snapshot = null;
    }
    if (!mounted || !_sampling || session != _samplingSession) {
      snapshot?.dispose();
      return;
    }
    if (snapshot == null) {
      setState(() {
        _sampling = false;
        _snapshot = null;
        _sampledColor = null;
      });
      widget.onEyedropperSamplingChanged?.call(false);
      return;
    }
    final sampled = snapshot.colorAt(_sampleGlobal);
    setState(() {
      _snapshot = snapshot;
      _sampledColor = sampled;
    });
  }

  void _handleEyedropperMove(Offset global) {
    if (!_sampling) return;
    final color = _snapshot?.colorAt(global) ?? _sampledColor;
    setState(() {
      _sampleGlobal = global;
      if (color != null) _sampledColor = color;
    });
  }

  void _finishEyedropper(Offset? global, {required bool commit}) {
    if (!_sampling) return;
    final snapshot = _snapshot;
    final color = commit
        ? (snapshot?.colorAt(global ?? _sampleGlobal) ?? _sampledColor)
        : null;
    _samplingSession++;
    setState(() {
      _sampling = false;
      _snapshot = null;
      _sampledColor = null;
    });
    snapshot?.dispose();
    widget.onEyedropperSamplingChanged?.call(false);
    if (color != null) {
      _eyedropperColor.value = null;
      _eyedropperColor.value = color;
    }
  }

  void _handleDragStart() {
    final box = _panelKey.currentContext?.findRenderObject() as RenderBox?;
    if (box == null || !box.hasSize) return;
    // Position centrée de référence, indépendante du déplacement en cours :
    // plusieurs événements de glissement peuvent arriver avant la frame
    // suivante, donc on ne relit pas la transformée peinte à chaque delta.
    _baseTopLeft = box.localToGlobal(Offset.zero) - _drag;
    _dragging = true;
  }

  void _handleDrag(Offset delta) {
    if (!_dragging) _handleDragStart();
    if (!_dragging) return;
    final box = _panelKey.currentContext?.findRenderObject() as RenderBox?;
    if (box == null || !box.hasSize) return;
    final screen = MediaQuery.sizeOf(context);
    final insets = MediaQuery.paddingOf(context);
    final target = _baseTopLeft + _drag + delta;
    const margin = 8.0;
    final minX = margin;
    final maxX = math.max(minX, screen.width - box.size.width - margin);
    final minY = insets.top + margin;
    final maxY = math.max(
      minY,
      screen.height - insets.bottom - box.size.height - margin,
    );
    final clamped = Offset(
      target.dx.clamp(minX, maxX),
      target.dy.clamp(minY, maxY),
    );
    final next = clamped - _baseTopLeft;
    if (next == _drag) return;
    setState(() => _drag = next);
  }

  void _handleDragEnd() {
    _dragging = false;
  }

  @override
  Widget build(BuildContext context) {
    final screen = MediaQuery.sizeOf(context);
    Offset? loupeCenter;
    if (_sampling && _snapshot != null) {
      const loupeSize = 116.0;
      const above = 108.0;
      var center = _sampleGlobal + const Offset(0, -above);
      if (center.dy - loupeSize / 2 < 8) {
        center = _sampleGlobal + const Offset(0, above);
      }
      final half = loupeSize / 2;
      final maxX = math.max(half + 8, screen.width - half - 8);
      final maxY = math.max(half + 8, screen.height - half - 8);
      loupeCenter = Offset(
        center.dx.clamp(half + 8, maxX).toDouble(),
        center.dy.clamp(half + 8, maxY).toDouble(),
      );
    }
    return SizedBox.expand(
      child: Stack(
        children: [
          Positioned.fill(
            child: Center(
              child: Transform.translate(
                offset: _drag,
                child: Offstage(
                  offstage: _sampling,
                  child: Material(
                    key: const ValueKey('color-picker-sheet'),
                    color: Colors.transparent,
                    child: KeyedSubtree(
                      key: _panelKey,
                      child: ColorPicker(
                        title: widget.title,
                        initialColor: widget.initialColor,
                        onChanged: widget.onChanged,
                        allowGradient: widget.allowGradient,
                        initialGradient: widget.initialGradient,
                        onGradientChanged: widget.onGradientChanged,
                        onClose: widget.onClose,
                        onSelectedGradientStopChanged:
                            widget.onSelectedGradientStopChanged,
                        onHeaderPanUpdate: _handleDrag,
                        onHeaderPanStart: _handleDragStart,
                        onHeaderPanEnd: _handleDragEnd,
                        eyedropperColor: _eyedropperColor,
                        onEyedropperStart: _handleEyedropperStart,
                        onEyedropperMove: _handleEyedropperMove,
                        onEyedropperEnd: (global) =>
                            _finishEyedropper(global, commit: true),
                        onEyedropperCancel: () =>
                            _finishEyedropper(null, commit: false),
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ),
          if (loupeCenter != null)
            Positioned(
              left: loupeCenter.dx - 58,
              top: loupeCenter.dy - 58,
              child: IgnorePointer(
                child: _EyedropperLoupe(
                  key: const ValueKey('color-picker-eyedropper-loupe'),
                  snapshot: _snapshot!,
                  globalPosition: _sampleGlobal,
                  colorArgb: _sampledColor ?? 0xFF000000,
                ),
              ),
            ),
        ],
      ),
    );
  }
}

/// Sélecteur de couleur compact flottant : titre, roue chromatique avec deux
/// curseurs en arc (luminosité et opacité), champ RGBA et nuancier rapide.
class ColorPicker extends StatefulWidget {
  const ColorPicker({
    super.key,
    required this.initialColor,
    required this.onChanged,
    this.title = 'Couleurs',
    this.onClose,
    this.allowGradient = false,
    this.initialGradient,
    this.onGradientChanged,
    this.onSelectedGradientStopChanged,
    this.eyedropperColor,
    this.onEyedropperStart,
    this.onEyedropperMove,
    this.onEyedropperEnd,
    this.onEyedropperCancel,
    this.onHeaderPanUpdate,
    this.onHeaderPanStart,
    this.onHeaderPanEnd,
  });

  final int initialColor;
  final ValueChanged<int> onChanged;
  final String title;
  final VoidCallback? onClose;

  /// Autorise les modes de dégradé (linéaire, radial, angulaire). Quand il
  /// est faux, le sélecteur reste en couleur fixe et masque la ligne des
  /// modes tout en conservant la barre de prévisualisation.
  final bool allowGradient;
  final ColorPickerGradient? initialGradient;
  final ValueChanged<ColorPickerGradient>? onGradientChanged;
  final ValueChanged<int>? onSelectedGradientStopChanged;

  /// Couleur prélevée par la pipette (pilote le composant quand la fenêtre est
  /// masquée pendant l'échantillonnage).
  final ValueListenable<int?>? eyedropperColor;
  final void Function(Offset globalPosition)? onEyedropperStart;
  final ValueChanged<Offset>? onEyedropperMove;
  final ValueChanged<Offset>? onEyedropperEnd;
  final VoidCallback? onEyedropperCancel;

  /// Glissement de l'en-tête pour déplacer la fenêtre flottante.
  final ValueChanged<Offset>? onHeaderPanUpdate;
  final VoidCallback? onHeaderPanStart;
  final VoidCallback? onHeaderPanEnd;

  @override
  State<ColorPicker> createState() => _ColorPickerState();
}

class _ColorPickerState extends State<ColorPicker> {
  late HSVColor _hsv;
  late double _alpha;
  late final TextEditingController _rgbaController;
  int _lastSyncedColor = 0;
  bool _hexFormat = false;
  ColorPickerMode _mode = ColorPickerMode.solid;
  List<ColorPickerGradientStop> _gradientStops = const [];
  int _selectedStop = 0;
  double _gradientAngle = 0;

  Color get _color => _hsv.withAlpha(_alpha).toColor();

  String _rgbaText() {
    final c = _color;
    final r = (c.r * 255).round();
    final g = (c.g * 255).round();
    final b = (c.b * 255).round();
    return 'rgba($r,$g,$b,${_alpha.toStringAsFixed(2)})';
  }

  String _hexText() {
    final c = _color;
    String channel(double value) =>
        (value * 255).round().clamp(0, 255).toRadixString(16).padLeft(2, '0');
    final rgb = '${channel(c.r)}${channel(c.g)}${channel(c.b)}';
    final alpha = (_alpha * 255).round().clamp(0, 255);
    final suffix = alpha < 255
        ? alpha.toRadixString(16).padLeft(2, '0').toUpperCase()
        : '';
    return '#${rgb.toUpperCase()}$suffix';
  }

  String _fieldText() => _hexFormat ? _hexText() : _rgbaText();

  @override
  void initState() {
    super.initState();
    _rgbaController = TextEditingController();
    widget.eyedropperColor?.addListener(_onEyedropperColor);
    final initialGradient = widget.initialGradient;
    if (widget.allowGradient &&
        initialGradient != null &&
        initialGradient.mode != ColorPickerMode.solid &&
        initialGradient.stops.length >= 2) {
      _mode = initialGradient.mode;
      _gradientStops = List.of(initialGradient.stops);
      _selectedStop = 0;
      _gradientAngle = initialGradient.angleDegrees.clamp(0.0, 360.0);
      _setEditingColor(_gradientStops.first.colorArgb);
      _lastSyncedColor = widget.initialColor;
    } else {
      _syncFromColor(widget.initialColor);
    }
    _syncRgbaText();
  }

  @override
  void didUpdateWidget(ColorPicker oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.eyedropperColor != widget.eyedropperColor) {
      oldWidget.eyedropperColor?.removeListener(_onEyedropperColor);
      widget.eyedropperColor?.addListener(_onEyedropperColor);
    }
    if (_mode == ColorPickerMode.solid &&
        widget.initialColor != oldWidget.initialColor &&
        widget.initialColor != _lastSyncedColor) {
      _syncFromColor(widget.initialColor);
      _syncRgbaText();
    }
  }

  @override
  void dispose() {
    widget.eyedropperColor?.removeListener(_onEyedropperColor);
    _rgbaController.dispose();
    super.dispose();
  }

  void _onEyedropperColor() {
    final argb = widget.eyedropperColor?.value;
    if (argb != null) _applySampledColor(argb);
  }

  void _applySampledColor(int argb) {
    if (_mode == ColorPickerMode.solid) {
      setState(() => _setEditingColor(argb));
      _syncRgbaText();
      _commitColor();
      return;
    }
    setState(() {
      _setEditingColor(argb);
      _writeSelectedStopColor(argb);
    });
    _syncRgbaText();
    _notifyGradient();
  }

  void _setEditingColor(int argb) {
    final color = Color(argb);
    _hsv = HSVColor.fromColor(color);
    _alpha = color.a;
  }

  void _syncFromColor(int argb) {
    _lastSyncedColor = argb;
    _setEditingColor(argb);
  }

  void _syncRgbaText() {
    final text = _fieldText();
    if (_rgbaController.text != text) {
      _rgbaController.text = text;
    }
  }

  void _commitColor() {
    final argb = _color.toARGB32();
    if (argb == _lastSyncedColor) return;
    _lastSyncedColor = argb;
    widget.onChanged(argb);
  }

  void _updateColor(VoidCallback change) {
    if (_mode == ColorPickerMode.solid) {
      setState(change);
      _syncRgbaText();
      _commitColor();
      return;
    }
    setState(() {
      change();
      _writeSelectedStopColor(_color.toARGB32());
    });
    _syncRgbaText();
    _notifyGradient();
  }

  void _writeSelectedStopColor(int argb) {
    if (_selectedStop < 0 || _selectedStop >= _gradientStops.length) return;
    _gradientStops = [
      for (var i = 0; i < _gradientStops.length; i++)
        i == _selectedStop
            ? ColorPickerGradientStop(
                offset: _gradientStops[i].offset,
                colorArgb: argb,
              )
            : _gradientStops[i],
    ];
  }

  ColorPickerGradient _gradientSnapshot() => ColorPickerGradient(
    mode: _mode,
    stops: List.unmodifiable(_gradientStops),
    angleDegrees: _gradientAngle,
  );

  void _notifyGradient() {
    widget.onGradientChanged?.call(_gradientSnapshot());
  }

  static int _defaultGradientEnd(int startArgb) {
    final color = Color(startArgb);
    final hsv = HSVColor.fromColor(color);
    final shifted = hsv.saturation < 0.08
        ? HSVColor.fromAHSV(1, 200, 0.72, hsv.value > 0.5 ? 0.42 : 0.96)
        : hsv.withHue((hsv.hue + 150) % 360);
    return shifted.withAlpha(color.a).toColor().toARGB32();
  }

  void _setMode(ColorPickerMode mode) {
    if (!widget.allowGradient || _mode == mode) return;
    if (mode == ColorPickerMode.solid) {
      setState(() {
        _mode = mode;
        _gradientStops = const [];
        _selectedStop = 0;
      });
      _syncRgbaText();
      // Le retour en couleur fixe doit toujours prévenir l'appelant, même si
      // la couleur sélectionnée est identique à la couleur initiale : il doit
      // pouvoir désactiver un éventuel remplissage dégradé.
      final argb = _color.toARGB32();
      _lastSyncedColor = argb;
      widget.onChanged(argb);
      return;
    }
    setState(() {
      if (_mode == ColorPickerMode.solid) {
        final current = _color.toARGB32();
        _gradientStops = [
          ColorPickerGradientStop(offset: 0, colorArgb: current),
          ColorPickerGradientStop(
            offset: 1,
            colorArgb: _defaultGradientEnd(current),
          ),
        ];
        _selectedStop = 0;
      }
      _mode = mode;
    });
    _syncRgbaText();
    _notifyGradient();
  }

  void _notifySelectedStop() {
    widget.onSelectedGradientStopChanged?.call(_selectedStop);
  }

  Color _interpolatedStopColor(double offset) {
    final sorted = [..._gradientStops]
      ..sort((a, b) => a.offset.compareTo(b.offset));
    if (sorted.isEmpty) return _color;
    if (offset <= sorted.first.offset) return Color(sorted.first.colorArgb);
    if (offset >= sorted.last.offset) return Color(sorted.last.colorArgb);
    for (var i = 0; i < sorted.length - 1; i++) {
      final a = sorted[i];
      final b = sorted[i + 1];
      if (offset >= a.offset && offset <= b.offset) {
        final span = b.offset - a.offset;
        final t = span <= 0 ? 0.0 : (offset - a.offset) / span;
        return Color.lerp(Color(a.colorArgb), Color(b.colorArgb), t) ??
            Color(a.colorArgb);
      }
    }
    return Color(sorted.last.colorArgb);
  }

  void _selectStop(int index) {
    if (_mode == ColorPickerMode.solid ||
        index < 0 ||
        index >= _gradientStops.length) {
      return;
    }
    if (index == _selectedStop) return;
    setState(() {
      _selectedStop = index;
      _setEditingColor(_gradientStops[index].colorArgb);
    });
    _syncRgbaText();
    _notifySelectedStop();
  }

  void _updateStopOffset(int index, double deltaFraction) {
    if (_mode == ColorPickerMode.solid ||
        index < 0 ||
        index >= _gradientStops.length) {
      return;
    }
    final current = _gradientStops[index].offset;
    final minOffset = index > 0
        ? _gradientStops[index - 1].offset + 0.005
        : 0.0;
    final maxOffset = index < _gradientStops.length - 1
        ? _gradientStops[index + 1].offset - 0.005
        : 1.0;
    final limitMin = minOffset.clamp(0.0, 1.0).toDouble();
    final limitMax = math.max(limitMin, maxOffset).clamp(0.0, 1.0).toDouble();
    final next = (current + deltaFraction).clamp(limitMin, limitMax).toDouble();
    if (next == current) return;
    setState(() {
      _gradientStops = [
        for (var i = 0; i < _gradientStops.length; i++)
          i == index
              ? ColorPickerGradientStop(
                  offset: next,
                  colorArgb: _gradientStops[i].colorArgb,
                )
              : _gradientStops[i],
      ];
    });
    _notifyGradient();
  }

  void _addStop() {
    if (_mode == ColorPickerMode.solid || _gradientStops.length < 2) return;
    final sorted = [..._gradientStops]
      ..sort((a, b) => a.offset.compareTo(b.offset));
    var bestStart = 0.0;
    var bestEnd = sorted.first.offset;
    var bestGap = bestEnd - bestStart;
    for (var i = 0; i < sorted.length - 1; i++) {
      final gap = sorted[i + 1].offset - sorted[i].offset;
      if (gap > bestGap) {
        bestGap = gap;
        bestStart = sorted[i].offset;
        bestEnd = sorted[i + 1].offset;
      }
    }
    final tailGap = 1.0 - sorted.last.offset;
    if (tailGap > bestGap) {
      bestGap = tailGap;
      bestStart = sorted.last.offset;
      bestEnd = 1.0;
    }
    if (bestGap <= 1e-6) return;
    final offset = ((bestStart + bestEnd) / 2).clamp(0.0, 1.0).toDouble();
    final color = _interpolatedStopColor(offset).toARGB32();
    // Insère dans l'ordre trié des offsets.
    var insertAt = 0;
    while (insertAt < sorted.length && sorted[insertAt].offset < offset) {
      insertAt++;
    }
    sorted.insert(
      insertAt,
      ColorPickerGradientStop(offset: offset, colorArgb: color),
    );
    setState(() {
      _gradientStops = sorted;
      _selectedStop = insertAt;
      _setEditingColor(color);
    });
    _syncRgbaText();
    _notifyGradient();
    _notifySelectedStop();
  }

  void _removeStop() {
    if (_mode == ColorPickerMode.solid || _gradientStops.length <= 2) return;
    final next = [..._gradientStops]..removeAt(_selectedStop);
    final nextIndex = _selectedStop.clamp(0, next.length - 1);
    setState(() {
      _gradientStops = next;
      _selectedStop = nextIndex;
      _setEditingColor(next[nextIndex].colorArgb);
    });
    _syncRgbaText();
    _notifyGradient();
    _notifySelectedStop();
  }

  void _setGradientAngle(double value) {
    if (_mode == ColorPickerMode.solid) return;
    final next = value.clamp(0.0, 360.0).roundToDouble();
    if (next == _gradientAngle) return;
    setState(() => _gradientAngle = next);
    _notifyGradient();
  }

  void _reverseGradient() {
    if (_mode == ColorPickerMode.solid || _gradientStops.length < 2) return;
    setState(() {
      final reversed = [
        for (final stop in _gradientStops.reversed)
          ColorPickerGradientStop(
            offset: (1 - stop.offset).clamp(0.0, 1.0),
            colorArgb: stop.colorArgb,
          ),
      ];
      _selectedStop = _gradientStops.length - 1 - _selectedStop;
      _gradientStops = reversed;
      _setEditingColor(_gradientStops[_selectedStop].colorArgb);
    });
    _syncRgbaText();
    _notifyGradient();
    _notifySelectedStop();
  }

  void _reset() {
    final initial = widget.initialColor;
    if (_mode != ColorPickerMode.solid) {
      final current = _color.toARGB32();
      setState(() {
        _setEditingColor(initial);
        _writeSelectedStopColor(initial);
      });
      _syncRgbaText();
      if (initial != current) _notifyGradient();
      return;
    }
    final current = _color.toARGB32();
    setState(() => _syncFromColor(initial));
    _syncRgbaText();
    if (initial != current) {
      _lastSyncedColor = current;
      _commitColor();
    }
  }

  void _applyInput(String raw) {
    final parsed = _hexFormat ? _parseHex(raw) : _parseRgba(raw);
    if (parsed == null) {
      _syncRgbaText();
      return;
    }
    final argb = parsed.$1;
    _updateColor(() {
      _hsv = HSVColor.fromColor(
        Color.fromARGB(
          255,
          (argb >> 16) & 0xFF,
          (argb >> 8) & 0xFF,
          argb & 0xFF,
        ),
      );
      _alpha = parsed.$2;
    });
    _syncRgbaText();
  }

  void _toggleFormat() {
    setState(() => _hexFormat = !_hexFormat);
    _syncRgbaText();
  }

  static (int, double)? _parseRgba(String raw) {
    final match = RegExp(
      r'^rgba?\(\s*([0-9.]+)\s*,\s*([0-9.]+)\s*,\s*([0-9.]+)(?:\s*,\s*([0-9.]+))?\s*\)$',
      caseSensitive: false,
    ).firstMatch(raw.trim());
    if (match == null) return null;
    final r = double.tryParse(match.group(1)!)?.round().clamp(0, 255);
    final g = double.tryParse(match.group(2)!)?.round().clamp(0, 255);
    final b = double.tryParse(match.group(3)!)?.round().clamp(0, 255);
    if (r == null || g == null || b == null) return null;
    var a = double.tryParse(match.group(4) ?? '1') ?? 1;
    if (a > 1) a /= 255;
    a = a.clamp(0.0, 1.0);
    final argb = ((a * 255).round() << 24) | (r << 16) | (g << 8) | b;
    return (argb, a);
  }

  static (int, double)? _parseHex(String raw) {
    var hex = raw.trim();
    if (hex.startsWith('#')) hex = hex.substring(1);
    if (hex.length == 6) hex = '${hex}FF';
    if (!RegExp(r'^[0-9a-fA-F]{8}$').hasMatch(hex)) return null;
    final r = int.parse(hex.substring(0, 2), radix: 16);
    final g = int.parse(hex.substring(2, 4), radix: 16);
    final b = int.parse(hex.substring(4, 6), radix: 16);
    final aByte = int.parse(hex.substring(6, 8), radix: 16);
    final argb = (aByte << 24) | (r << 16) | (g << 8) | b;
    return (argb, aByte / 255);
  }

  Widget _buildModeRow() {
    return Row(
      children: [
        Expanded(
          child: Container(
            height: 32,
            padding: const EdgeInsets.all(2),
            decoration: BoxDecoration(
              color: Colors.white.withValues(alpha: 0.05),
              borderRadius: BorderRadius.circular(Radii.pill),
              border: Border.all(color: Pal.border),
            ),
            child: Row(
              children: [
                for (final entry in const [
                  (
                    ColorPickerMode.solid,
                    'Couleur fixe',
                    'color-picker-mode-solid',
                  ),
                  (
                    ColorPickerMode.linear,
                    'Dégradé linéaire',
                    'color-picker-mode-linear',
                  ),
                  (
                    ColorPickerMode.radial,
                    'Dégradé radial',
                    'color-picker-mode-radial',
                  ),
                  (
                    ColorPickerMode.conic,
                    'Dégradé angulaire',
                    'color-picker-mode-conic',
                  ),
                ])
                  Expanded(
                    child: _ModeButton(
                      key: ValueKey(entry.$3),
                      mode: entry.$1,
                      tooltip: entry.$2,
                      active: _mode == entry.$1,
                      onTap: () => _setMode(entry.$1),
                    ),
                  ),
              ],
            ),
          ),
        ),
        const SizedBox(width: 6),
        _GradientReverseButton(
          key: const ValueKey('color-picker-reverse-gradient'),
          enabled: _mode != ColorPickerMode.solid,
          onTap: _reverseGradient,
        ),
      ],
    );
  }

  @override
  Widget build(BuildContext context) {
    final screen = MediaQuery.sizeOf(context);
    final panelWidth = math.min(324.0, math.max(296.0, screen.width - 16));
    final maxHeight = math.max(200.0, screen.height - 16);
    final c = _color;
    return SizedBox(
      width: panelWidth,
      child: ConstrainedBox(
        constraints: BoxConstraints(maxHeight: maxHeight),
        child: _PickerSurface(
          child: SingleChildScrollView(
            padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.s, Gaps.m, Gaps.m),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                GestureDetector(
                  key: widget.onHeaderPanUpdate == null
                      ? null
                      : const ValueKey('color-picker-drag-handle'),
                  behavior: HitTestBehavior.opaque,
                  onPanStart: widget.onHeaderPanUpdate == null
                      ? null
                      : (_) => widget.onHeaderPanStart?.call(),
                  onPanUpdate: widget.onHeaderPanUpdate == null
                      ? null
                      : (details) => widget.onHeaderPanUpdate!(details.delta),
                  onPanEnd: widget.onHeaderPanUpdate == null
                      ? null
                      : (_) => widget.onHeaderPanEnd?.call(),
                  onPanCancel: widget.onHeaderPanUpdate == null
                      ? null
                      : () => widget.onHeaderPanEnd?.call(),
                  child: Row(
                    children: [
                      Expanded(
                        child: Text(
                          widget.title,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: const TextStyle(
                            fontFamily: UiFont.family,
                            fontSize: 15.5,
                            fontWeight: FontWeight.w700,
                            color: Pal.text,
                            letterSpacing: -0.2,
                          ),
                        ),
                      ),
                      if (widget.onClose != null)
                        _PanelIconButton(
                          key: const ValueKey('color-picker-close'),
                          icon: Icons.close,
                          tooltip: 'Fermer',
                          onTap: widget.onClose!,
                        ),
                    ],
                  ),
                ),
                const SizedBox(height: 6),
                if (widget.allowGradient) ...[
                  _buildModeRow(),
                  const SizedBox(height: 6),
                ],
                if (_mode != ColorPickerMode.solid && widget.allowGradient)
                  Row(
                    children: [
                      _GradientStopActionButton(
                        key: const ValueKey(
                          'color-picker-gradient-remove-stop',
                        ),
                        icon: Icons.remove,
                        tooltip: 'Supprimer l\'arrêt sélectionné',
                        enabled: _gradientStops.length > 2,
                        onTap: _removeStop,
                      ),
                      const SizedBox(width: 4),
                      Expanded(
                        child: _GradientBar(
                          mode: _mode,
                          stops: _gradientStops,
                          selectedIndex: _selectedStop,
                          showHandles: true,
                          onSelect: _selectStop,
                          onOffsetDelta: _updateStopOffset,
                        ),
                      ),
                      const SizedBox(width: 4),
                      _GradientStopActionButton(
                        key: const ValueKey('color-picker-gradient-add-stop'),
                        icon: Icons.add,
                        tooltip: 'Ajouter un arrêt',
                        enabled: true,
                        onTap: _addStop,
                      ),
                    ],
                  )
                else
                  _GradientBar(
                    mode: _mode,
                    stops: _mode == ColorPickerMode.solid
                        ? [
                            ColorPickerGradientStop(
                              offset: 0,
                              colorArgb: c.toARGB32(),
                            ),
                            ColorPickerGradientStop(
                              offset: 1,
                              colorArgb: c.toARGB32(),
                            ),
                          ]
                        : _gradientStops,
                    selectedIndex: _mode == ColorPickerMode.solid
                        ? -1
                        : _selectedStop,
                    showHandles: _mode != ColorPickerMode.solid,
                    onSelect: _selectStop,
                    onOffsetDelta: _updateStopOffset,
                  ),
                if (widget.allowGradient && _mode != ColorPickerMode.solid) ...[
                  const SizedBox(height: 2),
                  _GradientAngleSlider(
                    value: _gradientAngle,
                    onChanged: _setGradientAngle,
                  ),
                ],
                const SizedBox(height: 6),
                Row(
                  crossAxisAlignment: CrossAxisAlignment.center,
                  children: [
                    _ColorWheelWithArcs(
                      key: const ValueKey('color-picker-wheel'),
                      hsv: _hsv,
                      alpha: _alpha,
                      onHsv: (v) => _updateColor(() => _hsv = v),
                      onAlpha: (v) => _updateColor(() => _alpha = v),
                    ),
                    const SizedBox(width: 4),
                    // Nuancier suggéré : 3 colonnes × 4 rangées compactes à
                    // droite de la roue (96×128), dans l'espace libre avant
                    // les boutons.
                    SizedBox(
                      width: 96,
                      child: Wrap(
                        spacing: 0,
                        runSpacing: 0,
                        children: [
                          for (final swatch in Pal.swatches)
                            _ColorSwatchButton(
                              key: ValueKey(
                                'color-picker-swatch-${swatch.toARGB32()}',
                              ),
                              color: swatch,
                              selected: swatch.toARGB32() == c.toARGB32(),
                              size: 32,
                              swatchSize: 26,
                              onTap: () => _updateColor(
                                () => _hsv = HSVColor.fromColor(swatch),
                              ),
                            ),
                        ],
                      ),
                    ),
                    const Spacer(),
                    Column(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        _PanelIconButton(
                          key: const ValueKey('color-picker-reset'),
                          icon: Icons.refresh,
                          tooltip: 'Réinitialiser',
                          onTap: _reset,
                        ),
                        const SizedBox(height: 10),
                        GestureDetector(
                          key: const ValueKey('color-picker-eyedropper-button'),
                          behavior: HitTestBehavior.opaque,
                          onLongPressStart: widget.onEyedropperStart == null
                              ? null
                              : (details) => widget.onEyedropperStart!(
                                  details.globalPosition,
                                ),
                          onLongPressMoveUpdate: widget.onEyedropperMove == null
                              ? null
                              : (details) => widget.onEyedropperMove!(
                                  details.globalPosition,
                                ),
                          onLongPressEnd: widget.onEyedropperEnd == null
                              ? null
                              : (details) => widget.onEyedropperEnd!(
                                  details.globalPosition,
                                ),
                          onLongPressCancel: widget.onEyedropperCancel,
                          child: _PanelIconButton(
                            key: const ValueKey('color-picker-eyedropper'),
                            icon: Icons.colorize,
                            tooltip: 'Pipette',
                            tooltipTriggerMode: TooltipTriggerMode.manual,
                            onTap: () => showToast(
                              context,
                              'Maintenez appuyé puis glissez pour prélever une couleur',
                            ),
                          ),
                        ),
                      ],
                    ),
                  ],
                ),
                const SizedBox(height: 6),
                Container(
                  key: const ValueKey('color-picker-value-box'),
                  height: 34,
                  decoration: BoxDecoration(
                    color: Colors.white.withValues(alpha: 0.05),
                    borderRadius: BorderRadius.circular(10),
                    border: Border.all(color: Pal.border),
                  ),
                  child: Row(
                    children: [
                      Tooltip(
                        message: _hexFormat ? 'Passer en RGB' : 'Passer en HEX',
                        child: Semantics(
                          button: true,
                          label: _hexFormat ? 'HEX' : 'RGB',
                          excludeSemantics: true,
                          child: Material(
                            color: Colors.transparent,
                            borderRadius: BorderRadius.circular(9),
                            clipBehavior: Clip.antiAlias,
                            child: InkWell(
                              key: const ValueKey('color-picker-format-toggle'),
                              onTap: _toggleFormat,
                              child: Container(
                                width: 54,
                                height: 34,
                                alignment: Alignment.center,
                                decoration: BoxDecoration(
                                  border: Border(
                                    right: BorderSide(color: Pal.border),
                                  ),
                                ),
                                child: Text(
                                  _hexFormat ? 'HEX' : 'RGB',
                                  style: const TextStyle(
                                    fontFamily: UiFont.family,
                                    fontSize: 11,
                                    fontWeight: FontWeight.w700,
                                    color: Pal.textDim,
                                    letterSpacing: 0.4,
                                  ),
                                ),
                              ),
                            ),
                          ),
                        ),
                      ),
                      Expanded(
                        child: TextField(
                          key: const ValueKey('color-picker-rgba-field'),
                          controller: _rgbaController,
                          onSubmitted: _applyInput,
                          textInputAction: TextInputAction.done,
                          style: const TextStyle(
                            fontFamily: UiFont.family,
                            fontSize: 11,
                            color: Pal.text,
                            fontFeatures: [FontFeature.tabularFigures()],
                          ),
                          decoration: const InputDecoration(
                            isDense: true,
                            border: InputBorder.none,
                            enabledBorder: InputBorder.none,
                            focusedBorder: InputBorder.none,
                            contentPadding: EdgeInsets.symmetric(
                              horizontal: 8,
                              vertical: 8,
                            ),
                          ),
                        ),
                      ),
                    ],
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class _EyedropperLoupe extends StatelessWidget {
  const _EyedropperLoupe({
    super.key,
    required this.snapshot,
    required this.globalPosition,
    required this.colorArgb,
  });

  final ColorPickerScreenSnapshot snapshot;
  final Offset globalPosition;
  final int colorArgb;

  @override
  Widget build(BuildContext context) {
    return Container(
      width: 116,
      height: 116,
      clipBehavior: Clip.antiAlias,
      decoration: BoxDecoration(
        shape: BoxShape.circle,
        color: Color(colorArgb),
        boxShadow: [
          BoxShadow(
            color: Colors.black.withValues(alpha: 0.45),
            blurRadius: 18,
            offset: const Offset(0, 6),
          ),
        ],
      ),
      foregroundDecoration: BoxDecoration(
        shape: BoxShape.circle,
        border: Border.all(color: Colors.white, width: 3),
      ),
      child: CustomPaint(
        painter: _EyedropperLoupePainter(
          snapshot: snapshot,
          globalPosition: globalPosition,
          colorArgb: colorArgb,
        ),
        child: const SizedBox.expand(),
      ),
    );
  }
}

class _EyedropperLoupePainter extends CustomPainter {
  _EyedropperLoupePainter({
    required this.snapshot,
    required this.globalPosition,
    required this.colorArgb,
  });

  final ColorPickerScreenSnapshot snapshot;
  final Offset globalPosition;
  final int colorArgb;

  @override
  void paint(Canvas canvas, Size size) {
    final center = size.center(Offset.zero);
    final radius = math.min(size.width, size.height) / 2;
    final rect = Rect.fromCircle(center: center, radius: radius);
    canvas.save();
    canvas.clipPath(Path()..addOval(rect));
    canvas.drawRect(rect, Paint()..color = Color(colorArgb));
    final image = snapshot.image;
    if (image != null && image.width > 0 && image.height > 0) {
      final ratio = snapshot.pixelRatio;
      final px = globalPosition.dx * ratio;
      final py = globalPosition.dy * ratio;
      const sampleSpan = 18.0;
      final srcW = math.min(
        sampleSpan * ratio,
        math.min(image.width.toDouble(), image.height.toDouble()),
      );
      final half = srcW / 2;
      final left = (px - half)
          .clamp(0.0, math.max(0.0, image.width - srcW))
          .toDouble();
      final top = (py - half)
          .clamp(0.0, math.max(0.0, image.height - srcW))
          .toDouble();
      final src = Rect.fromLTWH(left, top, srcW, srcW);
      canvas.drawImageRect(
        image,
        src,
        rect,
        Paint()
          ..filterQuality = FilterQuality.none
          ..isAntiAlias = false,
      );
    }

    final halo = Paint()
      ..color = Colors.black.withValues(alpha: 0.55)
      ..strokeWidth = 2.8
      ..strokeCap = StrokeCap.round;
    final line = Paint()
      ..color = Colors.white.withValues(alpha: 0.95)
      ..strokeWidth = 1.3
      ..strokeCap = StrokeCap.round;
    const gap = 6.5;
    final outer = radius * 0.62;
    for (final paint in [halo, line]) {
      canvas.drawLine(
        center - Offset(outer, 0),
        center - Offset(gap, 0),
        paint,
      );
      canvas.drawLine(
        center + Offset(gap, 0),
        center + Offset(outer, 0),
        paint,
      );
      canvas.drawLine(
        center - Offset(0, outer),
        center - Offset(0, gap),
        paint,
      );
      canvas.drawLine(
        center + Offset(0, gap),
        center + Offset(0, outer),
        paint,
      );
    }
    canvas.drawCircle(
      center,
      5.5,
      Paint()..color = Colors.black.withValues(alpha: 0.5),
    );
    canvas.drawCircle(
      center,
      4.8,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.6
        ..color = Colors.white,
    );
    canvas.restore();
  }

  @override
  bool shouldRepaint(_EyedropperLoupePainter old) =>
      old.snapshot != snapshot ||
      old.globalPosition != globalPosition ||
      old.colorArgb != colorArgb;
}

class _ModeButton extends StatelessWidget {
  const _ModeButton({
    super.key,
    required this.mode,
    required this.tooltip,
    required this.active,
    required this.onTap,
  });

  final ColorPickerMode mode;
  final String tooltip;
  final bool active;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Tooltip(
      message: tooltip,
      child: Semantics(
        button: true,
        selected: active,
        label: tooltip,
        excludeSemantics: true,
        child: Material(
          color: active ? Pal.accent : Colors.transparent,
          shape: const StadiumBorder(),
          clipBehavior: Clip.antiAlias,
          child: InkWell(
            onTap: onTap,
            customBorder: const StadiumBorder(),
            hoverColor: Colors.white.withValues(alpha: 0.12),
            child: SizedBox(
              height: 28,
              child: Center(
                child: CustomPaint(
                  size: const Size(16, 16),
                  painter: _ModeGlyphPainter(mode: mode, active: active),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _ModeGlyphPainter extends CustomPainter {
  _ModeGlyphPainter({required this.mode, required this.active});

  final ColorPickerMode mode;
  final bool active;

  @override
  void paint(Canvas canvas, Size size) {
    final rect = Offset.zero & size;
    final rrect = RRect.fromRectAndRadius(
      rect.deflate(0.5),
      const Radius.circular(3.5),
    );
    final strong = Colors.white.withValues(alpha: active ? 0.96 : 0.82);
    final soft = Colors.white.withValues(alpha: active ? 0.28 : 0.16);
    canvas.save();
    canvas.clipRRect(rrect);
    final paint = Paint();
    switch (mode) {
      case ColorPickerMode.solid:
        paint.color = strong;
        canvas.drawRect(rect, paint);
      case ColorPickerMode.linear:
        paint.shader = LinearGradient(
          begin: Alignment.topLeft,
          end: Alignment.bottomRight,
          colors: [strong, soft],
        ).createShader(rect);
        canvas.drawRect(rect, paint);
      case ColorPickerMode.radial:
        paint.shader = RadialGradient(colors: [strong, soft])
            .createShader(rect);
        canvas.drawRect(rect, paint);
      case ColorPickerMode.conic:
        paint.shader = SweepGradient(colors: [strong, soft, strong])
            .createShader(rect);
        canvas.drawRect(rect, paint);
    }
    canvas.restore();
    canvas.drawRRect(
      rrect,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1
        ..color = Colors.white.withValues(alpha: active ? 0.85 : 0.38),
    );
  }

  @override
  bool shouldRepaint(_ModeGlyphPainter old) =>
      old.mode != mode || old.active != active;
}

class _GradientReverseButton extends StatelessWidget {
  const _GradientReverseButton({
    super.key,
    required this.enabled,
    required this.onTap,
  });

  final bool enabled;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Tooltip(
      message: 'Inverser le dégradé',
      child: Semantics(
        button: true,
        enabled: enabled,
        label: 'Inverser le dégradé',
        excludeSemantics: true,
        child: Material(
          color: Colors.white.withValues(alpha: enabled ? 0.06 : 0.025),
          shape: StadiumBorder(side: BorderSide(color: Pal.border)),
          clipBehavior: Clip.antiAlias,
          child: InkWell(
            onTap: enabled ? onTap : null,
            customBorder: const StadiumBorder(),
            child: SizedBox(
              width: 40,
              height: 32,
              child: Icon(
                Icons.swap_horiz,
                size: 18,
                color: enabled ? Pal.text : Pal.textFaint,
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _GradientStopActionButton extends StatelessWidget {
  const _GradientStopActionButton({
    super.key,
    required this.icon,
    required this.tooltip,
    required this.enabled,
    required this.onTap,
  });

  final IconData icon;
  final String tooltip;
  final bool enabled;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Tooltip(
      message: tooltip,
      child: Semantics(
        button: true,
        enabled: enabled,
        label: tooltip,
        excludeSemantics: true,
        child: Material(
          color: Colors.white.withValues(alpha: enabled ? 0.06 : 0.025),
          shape: const CircleBorder(),
          clipBehavior: Clip.antiAlias,
          child: InkWell(
            onTap: enabled ? onTap : null,
            customBorder: const CircleBorder(),
            child: SizedBox(
              width: 28,
              height: 28,
              child: Icon(
                icon,
                size: 16,
                color: enabled ? Pal.text : Pal.textFaint,
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _GradientAngleSlider extends StatelessWidget {
  const _GradientAngleSlider({required this.value, required this.onChanged});

  final double value;
  final ValueChanged<double> onChanged;

  @override
  Widget build(BuildContext context) {
    return Row(
      children: [
        const Icon(Icons.rotate_right, size: 15, color: Pal.textDim),
        const SizedBox(width: 2),
        Expanded(
          child: SizedBox(
            height: 28,
            child: SliderTheme(
              data: SliderThemeData(
                trackHeight: 2,
                thumbShape: const RoundSliderThumbShape(
                  enabledThumbRadius: 5.5,
                ),
                overlayShape: const RoundSliderOverlayShape(overlayRadius: 10),
                activeTrackColor: Pal.accent,
                inactiveTrackColor: Pal.border,
                thumbColor: Colors.white,
                overlayColor: Pal.accent.withValues(alpha: 0.22),
              ),
              child: Slider(
                key: const ValueKey('color-picker-gradient-angle-slider'),
                value: value.clamp(0.0, 360.0),
                min: 0,
                max: 360,
                onChanged: onChanged,
                semanticFormatterCallback: (v) => 'Angle ${v.round()}°',
              ),
            ),
          ),
        ),
        SizedBox(
          width: 36,
          child: Text(
            '${value.round()}°',
            textAlign: TextAlign.right,
            style: const TextStyle(
              fontFamily: UiFont.family,
              fontSize: 11,
              color: Pal.textDim,
              fontFeatures: [FontFeature.tabularFigures()],
            ),
          ),
        ),
      ],
    );
  }
}

class _GradientBar extends StatelessWidget {
  const _GradientBar({
    required this.mode,
    required this.stops,
    required this.selectedIndex,
    required this.showHandles,
    required this.onSelect,
    required this.onOffsetDelta,
  });

  final ColorPickerMode mode;
  final List<ColorPickerGradientStop> stops;
  final int selectedIndex;
  final bool showHandles;
  final ValueChanged<int> onSelect;
  final void Function(int index, double deltaFraction) onOffsetDelta;

  @override
  Widget build(BuildContext context) {
    return SizedBox(
      height: 34,
      child: LayoutBuilder(
        builder: (context, constraints) {
          const handleSize = 26.0;
          final range = math.max(0.0, constraints.maxWidth - handleSize);
          final sorted = [...stops]
            ..sort((a, b) => a.offset.compareTo(b.offset));
          final colors = sorted.map((s) => Color(s.colorArgb)).toList();
          final offsets = sorted.map((s) => s.offset.clamp(0.0, 1.0)).toList();
          final gradient = switch (mode) {
            ColorPickerMode.solid => LinearGradient(
              colors: [colors.first, colors.first],
            ),
            ColorPickerMode.linear => LinearGradient(
              begin: Alignment.centerLeft,
              end: Alignment.centerRight,
              colors: colors,
              stops: offsets,
            ),
            ColorPickerMode.radial => RadialGradient(
              center: Alignment.center,
              radius: 1,
              colors: colors,
              stops: offsets,
            ),
            ColorPickerMode.conic => SweepGradient(
              colors: colors,
              stops: offsets,
            ),
          };
          final order = [
            for (var i = 0; i < stops.length; i++)
              if (i != selectedIndex) i,
            if (selectedIndex >= 0 && selectedIndex < stops.length)
              selectedIndex,
          ];
          return Stack(
            clipBehavior: Clip.none,
            children: [
              Positioned(
                left: 0,
                right: 0,
                top: 6,
                height: 22,
                child: Container(
                  key: const ValueKey('color-picker-gradient-bar'),
                  decoration: BoxDecoration(
                    borderRadius: BorderRadius.circular(Radii.pill),
                    border: Border.all(color: Pal.glassBorder),
                    gradient: gradient,
                  ),
                ),
              ),
              if (showHandles)
                for (final i in order)
                  Positioned(
                    left: stops[i].offset.clamp(0.0, 1.0) * range,
                    top: 4,
                    width: handleSize,
                    height: handleSize,
                    child: GestureDetector(
                      key: ValueKey('color-picker-gradient-stop-$i'),
                      behavior: HitTestBehavior.opaque,
                      onTap: () => onSelect(i),
                      onPanStart: (_) => onSelect(i),
                      onPanUpdate: (details) => onOffsetDelta(
                        i,
                        range <= 0 ? 0 : details.delta.dx / range,
                      ),
                      child: Container(
                        decoration: BoxDecoration(
                          color: Color(stops[i].colorArgb),
                          shape: BoxShape.circle,
                          border: Border.all(
                            color: i == selectedIndex
                                ? Colors.white
                                : Colors.white70,
                            width: i == selectedIndex ? 3 : 2.5,
                          ),
                          boxShadow: [
                            BoxShadow(
                              color: Colors.black.withValues(alpha: 0.35),
                              blurRadius: 4,
                              offset: const Offset(0, 1),
                            ),
                          ],
                        ),
                      ),
                    ),
                  ),
            ],
          );
        },
      ),
    );
  }
}

/// Fond gris opaque du sélecteur : pas de flou d'arrière-plan pour préserver
/// les performances, tout en gardant la bordure et l'ombre des fenêtres
/// flottantes.
class _PickerSurface extends StatelessWidget {
  const _PickerSurface({required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) {
    final shape = BorderRadius.circular(23);
    return DecoratedBox(
      decoration: BoxDecoration(
        color: Pal.surfaceAlt,
        borderRadius: shape,
        border: Border.all(color: Pal.glassBorder),
        boxShadow: [
          BoxShadow(
            color: Colors.black.withValues(alpha: 0.42),
            blurRadius: 24,
            spreadRadius: -4,
            offset: const Offset(0, 10),
          ),
        ],
      ),
      child: ClipRRect(
        borderRadius: shape,
        child: Material(type: MaterialType.transparency, child: child),
      ),
    );
  }
}

class _PanelIconButton extends StatelessWidget {
  const _PanelIconButton({
    super.key,
    required this.icon,
    required this.tooltip,
    required this.onTap,
    this.tooltipTriggerMode,
  });

  final IconData icon;
  final String tooltip;
  final VoidCallback onTap;
  final TooltipTriggerMode? tooltipTriggerMode;

  @override
  Widget build(BuildContext context) {
    return Tooltip(
      message: tooltip,
      triggerMode: tooltipTriggerMode,
      child: Semantics(
        button: true,
        label: tooltip,
        excludeSemantics: true,
        child: Material(
          color: Colors.transparent,
          shape: const CircleBorder(),
          clipBehavior: Clip.antiAlias,
          child: InkWell(
            onTap: onTap,
            customBorder: const CircleBorder(),
            child: SizedBox(
              width: 28,
              height: 28,
              child: Icon(icon, size: 16, color: Pal.textDim),
            ),
          ),
        ),
      ),
    );
  }
}

class _ColorWheelWithArcs extends StatefulWidget {
  const _ColorWheelWithArcs({
    super.key,
    required this.hsv,
    required this.alpha,
    required this.onHsv,
    required this.onAlpha,
  });

  final HSVColor hsv;
  final double alpha;
  final ValueChanged<HSVColor> onHsv;
  final ValueChanged<double> onAlpha;

  static const double _width = 166;
  static const double _height = 128;

  @override
  State<_ColorWheelWithArcs> createState() => _ColorWheelWithArcsState();
}

enum _WheelTarget { wheel, value, alpha }

class _ColorWheelWithArcsState extends State<_ColorWheelWithArcs> {
  _WheelTarget? _target;

  static const double _wheelRadius = 46;
  static const double _arcRadius = 63;
  static const Offset _center = Offset(
    _ColorWheelWithArcs._width / 2,
    _ColorWheelWithArcs._height / 2,
  );

  void _start(Offset local) {
    final d = local - _center;
    final dist = d.distance;
    if (dist <= _wheelRadius + 9) {
      _target = _WheelTarget.wheel;
      _update(local);
      return;
    }
    if (dist < _wheelRadius + 14 || dist > _arcRadius + 18) {
      _target = null;
      return;
    }
    _target = d.dx < 0 ? _WheelTarget.value : _WheelTarget.alpha;
    _update(local);
  }

  void _update(Offset local) {
    final target = _target;
    if (target == null) return;
    final d = local - _center;
    final dist = d.distance;
    final angle = math.atan2(d.dy, d.dx) * 180 / math.pi;
    switch (target) {
      case _WheelTarget.wheel:
        // Le glissement continue de piloter la teinte/saturation même si le
        // doigt sort du disque : la saturation est bornée au bord du cercle.
        final sat = (dist / (_wheelRadius - 4)).clamp(0.0, 1.0);
        final hue = (angle + 90 + 360) % 360;
        widget.onHsv(HSVColor.fromAHSV(1, hue, sat, widget.hsv.value));
      case _WheelTarget.value:
        var a = angle;
        if (a < 0) a += 360;
        final value = ((a - 135) / 90).clamp(0.0, 1.0);
        widget.onHsv(
          HSVColor.fromAHSV(1, widget.hsv.hue, widget.hsv.saturation, value),
        );
      case _WheelTarget.alpha:
        final nextAlpha = ((45 - angle) / 90).clamp(0.0, 1.0);
        widget.onAlpha(nextAlpha);
    }
  }

  @override
  Widget build(BuildContext context) {
    return GestureDetector(
      behavior: HitTestBehavior.opaque,
      onPanDown: (d) => _start(d.localPosition),
      onPanUpdate: (d) => _update(d.localPosition),
      onPanEnd: (_) => _target = null,
      onPanCancel: () => _target = null,
      child: CustomPaint(
        size: const Size(
          _ColorWheelWithArcs._width,
          _ColorWheelWithArcs._height,
        ),
        painter: _ColorWheelArcsPainter(hsv: widget.hsv, alpha: widget.alpha),
      ),
    );
  }
}

class _ColorWheelArcsPainter extends CustomPainter {
  _ColorWheelArcsPainter({required this.hsv, required this.alpha});

  final HSVColor hsv;
  final double alpha;

  static const double _wheelRadius = 46;
  static const double _arcRadius = 63;

  @override
  void paint(Canvas canvas, Size size) {
    final center = size.center(Offset.zero);
    final wheelRect = Rect.fromCircle(center: center, radius: _wheelRadius);
    final hueColor = HSVColor.fromAHSV(1, hsv.hue, 1, 1).toColor();

    // Disque teinte + saturation, assombri selon la luminosité.
    canvas.drawCircle(
      center,
      _wheelRadius,
      Paint()..shader = colorWheelHueGradient().createShader(wheelRect),
    );
    canvas.drawCircle(
      center,
      _wheelRadius,
      Paint()
        ..shader = RadialGradient(
          colors: [Colors.white, Colors.white.withValues(alpha: 0)],
        ).createShader(wheelRect),
    );
    if (hsv.value < 0.999) {
      canvas.drawCircle(
        center,
        _wheelRadius,
        Paint()..color = Colors.black.withValues(alpha: 1 - hsv.value),
      );
    }
    canvas.drawCircle(
      center,
      _wheelRadius,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1
        ..color = Pal.glassBorder,
    );

    // Deux curseurs en arc autour du disque : luminosité (gauche) et
    // opacité (droite).
    _drawArcGradient(
      canvas,
      center,
      _arcRadius,
      135,
      225,
      (t) => Color.lerp(Colors.black, hueColor, t)!,
    );
    _drawArcGradient(
      canvas,
      center,
      _arcRadius,
      45,
      -45,
      (t) => hsv.toColor().withValues(alpha: t),
      underlay: Colors.white.withValues(alpha: 0.12),
    );

    // Poignée du disque.
    final hueAngle = (hsv.hue - 90) * math.pi / 180;
    final marker =
        center +
        Offset(math.cos(hueAngle), math.sin(hueAngle)) *
            (_wheelRadius * hsv.saturation);
    _drawHandle(canvas, marker);

    // Poignées des arcs.
    final leftAngle = (135 + 90 * hsv.value) * math.pi / 180;
    _drawHandle(
      canvas,
      center + Offset(math.cos(leftAngle), math.sin(leftAngle)) * _arcRadius,
    );
    final rightAngle = (45 - 90 * alpha) * math.pi / 180;
    _drawHandle(
      canvas,
      center + Offset(math.cos(rightAngle), math.sin(rightAngle)) * _arcRadius,
    );
  }

  void _drawArcGradient(
    Canvas canvas,
    Offset center,
    double radius,
    double startDeg,
    double endDeg,
    Color Function(double t) colorAt, {
    Color? underlay,
  }) {
    final rect = Rect.fromCircle(center: center, radius: radius);
    if (underlay != null) {
      canvas.drawArc(
        rect,
        startDeg * math.pi / 180,
        (endDeg - startDeg) * math.pi / 180,
        false,
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = 6
          ..strokeCap = StrokeCap.round
          ..color = underlay,
      );
    }
    const segments = 36;
    final paint = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 6;
    for (var i = 0; i < segments; i++) {
      final t0 = i / segments;
      final t1 = (i + 1) / segments;
      final a0 = (startDeg + (endDeg - startDeg) * t0) * math.pi / 180;
      final a1 = (startDeg + (endDeg - startDeg) * t1) * math.pi / 180;
      paint.color = colorAt((t0 + t1) * 0.5);
      final p0 = center + Offset(math.cos(a0), math.sin(a0)) * radius;
      final p1 = center + Offset(math.cos(a1), math.sin(a1)) * radius;
      canvas.drawLine(p0, p1, paint);
    }
  }

  void _drawHandle(Canvas canvas, Offset position) {
    canvas.drawCircle(
      position,
      7.5,
      Paint()..color = Colors.black.withValues(alpha: 0.28),
    );
    canvas.drawCircle(position, 6, Paint()..color = Colors.white);
    canvas.drawCircle(
      position,
      6,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1
        ..color = Colors.black.withValues(alpha: 0.18),
    );
  }

  @override
  bool shouldRepaint(_ColorWheelArcsPainter old) =>
      old.hsv != hsv || old.alpha != alpha;
}

/// Champ de couleur réutilisable : aperçu cliquable (ouvre [showColorPicker])
/// et rangée de pastilles rapides. Les clés `prefix-ARGB` sont stables pour
/// les tests et les usages existants.
class ColorField extends StatelessWidget {
  const ColorField({
    super.key,
    required this.colorArgb,
    required this.onChanged,
    this.label,
    this.prefix,
    this.showSwatches = true,
  });

  final int colorArgb;
  final ValueChanged<int> onChanged;
  final String? label;
  final String? prefix;
  final bool showSwatches;

  @override
  Widget build(BuildContext context) {
    final colors = <Color>[...Pal.swatches, Colors.black, Colors.white];
    final current = 0xFF000000 | colorArgb;
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Semantics(
            button: true,
            label: '${label ?? 'Couleur'} ${hexOf(Color(colorArgb))}',
            child: InkWell(
              key: prefix == null ? null : ValueKey('$prefix-open'),
              borderRadius: BorderRadius.circular(Radii.s),
              onTap: () => showColorPicker(
                context,
                title: label ?? 'Couleur',
                initialColor: colorArgb,
                onChanged: onChanged,
              ),
              child: ConstrainedBox(
                constraints: const BoxConstraints(minHeight: 48),
                child: Padding(
                  padding: const EdgeInsets.symmetric(vertical: 4),
                  child: Row(
                    children: [
                      Container(
                        width: 24,
                        height: 24,
                        decoration: BoxDecoration(
                          color: Color(colorArgb),
                          borderRadius: BorderRadius.circular(5),
                          border: Border.all(color: Pal.border),
                        ),
                      ),
                      const SizedBox(width: Gaps.s),
                      if (label != null)
                        Expanded(
                          child: Text(
                            label!,
                            style: const TextStyle(fontSize: 12),
                          ),
                        )
                      else
                        const Spacer(),
                      Text(
                        hexOf(Color(colorArgb)),
                        style: const TextStyle(
                          fontSize: 11,
                          color: Pal.textDim,
                          fontFeatures: [FontFeature.tabularFigures()],
                        ),
                      ),
                      const SizedBox(width: 6),
                      const Icon(Icons.tune, size: 14, color: Pal.textDim),
                    ],
                  ),
                ),
              ),
            ),
          ),
          if (showSwatches) ...[
            const SizedBox(height: Gaps.xs),
            Wrap(
              spacing: 4,
              runSpacing: 4,
              children: [
                for (final c in colors)
                  _ColorSwatchButton(
                    key: prefix == null
                        ? null
                        : ValueKey('$prefix-${c.toARGB32()}'),
                    color: c,
                    selected: c.toARGB32() == current,
                    size: 40,
                    swatchSize: 28,
                    onTap: () => onChanged(0xFF000000 | c.toARGB32()),
                  ),
              ],
            ),
          ],
        ],
      ),
    );
  }
}

class _ColorSwatchButton extends StatelessWidget {
  const _ColorSwatchButton({
    super.key,
    required this.color,
    required this.selected,
    required this.size,
    required this.swatchSize,
    required this.onTap,
  });

  final Color color;
  final bool selected;
  final double size;
  final double swatchSize;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Semantics(
      button: true,
      selected: selected,
      label: 'Couleur ${hexOf(color)}',
      child: SizedBox(
        width: size,
        height: size,
        child: Center(
          child: Material(
            color: Colors.transparent,
            shape: const CircleBorder(),
            clipBehavior: Clip.antiAlias,
            child: InkWell(
              customBorder: const CircleBorder(),
              onTap: onTap,
              focusColor: Pal.accent.withValues(alpha: 0.48),
              hoverColor: Colors.white.withValues(alpha: 0.14),
              child: SizedBox(
                width: size,
                height: size,
                child: Center(
                  child: Container(
                    width: swatchSize,
                    height: swatchSize,
                    decoration: BoxDecoration(
                      color: color,
                      shape: BoxShape.circle,
                      border: Border.all(
                        color: selected ? Colors.white : Pal.border,
                        width: selected ? 2 : 1,
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
