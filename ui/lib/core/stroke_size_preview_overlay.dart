import 'package:material_ui/material_ui.dart';

import 'pill_slider.dart';

/// Affiche l'aperçu circulaire d'une taille de trait en superposition
/// au-dessus de [child] pendant le réglage, sans réserver de place dans la
/// mise en page.
class StrokeSizePreviewOverlay extends StatefulWidget {
  const StrokeSizePreviewOverlay({
    super.key,
    required this.visible,
    required this.value,
    required this.min,
    required this.max,
    required this.child,
    this.previewKey,
    this.color = Colors.white,
    this.displayScale = 1.0,
    this.valueLabel,
  });

  final bool visible;
  final double value;
  final double min;
  final double max;
  final Widget child;
  final Key? previewKey;
  final Color color;
  final double displayScale;
  final String? valueLabel;

  @override
  State<StrokeSizePreviewOverlay> createState() =>
      _StrokeSizePreviewOverlayState();
}

class _StrokeSizePreviewOverlayState extends State<StrokeSizePreviewOverlay> {
  final OverlayPortalController _portal = OverlayPortalController();
  final LayerLink _link = LayerLink();

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) _portal.show();
    });
  }

  @override
  Widget build(BuildContext context) {
    return OverlayPortal(
      controller: _portal,
      overlayChildBuilder: (overlayContext) {
        if (!widget.visible) return const SizedBox.shrink();
        return Align(
          alignment: Alignment.topLeft,
          child: CompositedTransformFollower(
            link: _link,
            showWhenUnlinked: false,
            targetAnchor: Alignment.topCenter,
            followerAnchor: Alignment.bottomCenter,
            offset: const Offset(0, -4),
            child: IgnorePointer(
              child: SizedBox(
                width: 160,
                height: StrokeSizePreview.height,
                child: StrokeSizePreview(
                  key: widget.previewKey,
                  value: widget.value,
                  min: widget.min,
                  max: widget.max,
                  color: widget.color,
                  displayScale: widget.displayScale,
                  valueLabel: widget.valueLabel,
                ),
              ),
            ),
          ),
        );
      },
      child: CompositedTransformTarget(link: _link, child: widget.child),
    );
  }
}
