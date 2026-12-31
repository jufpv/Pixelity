import 'package:material_ui/material_ui.dart';

import '../../../core/pill.dart';

/// Item action/couleur du carrousel horizontal du panneau Propriétés.
class PropertyCarouselButton extends StatelessWidget {
  const PropertyCarouselButton({
    super.key,
    this.buttonKey,
    required this.icon,
    required this.tooltip,
    required this.active,
    required this.onTap,
    this.iconBuilder,
  });

  /// Clé posée directement sur le [PillButton] interne (les tests et les
  /// appelants manipulent le bouton, pas son enveloppe de largeur).
  final Key? buttonKey;
  final IconData icon;
  final String tooltip;
  final bool active;
  final VoidCallback? onTap;
  final Widget Function(Color color)? iconBuilder;

  @override
  Widget build(BuildContext context) {
    return SizedBox(
      width: PillButton.width,
      child: PillButton(
        key: buttonKey,
        icon: icon,
        tooltip: tooltip,
        active: active,
        onTap: onTap,
        iconBuilder: iconBuilder,
      ),
    );
  }
}

/// Carrousel horizontal partagé par les panneaux Propriétés (modes de Dessin,
/// actions de Disposition, actions de Plume).
///
/// Le [ShaderMask] reste toujours présent afin de préserver le
/// [ScrollController] et sa position ; seul son dégradé change quand la fin du
/// contenu est atteinte.
class PropertyCarousel extends StatefulWidget {
  const PropertyCarousel({
    super.key,
    required this.children,
    this.switchKey,
    this.carouselKey,
    this.fadeKey,
  });

  final List<Widget> children;
  final Key? switchKey;
  final Key? carouselKey;
  final Key? fadeKey;

  @override
  State<PropertyCarousel> createState() => _PropertyCarouselState();
}

class _PropertyCarouselState extends State<PropertyCarousel> {
  final ScrollController _scroll = ScrollController();
  bool _canScrollRight = false;

  @override
  void initState() {
    super.initState();
    _scroll.addListener(_updateScrollHint);
    WidgetsBinding.instance.addPostFrameCallback((_) => _updateScrollHint());
  }

  @override
  void didUpdateWidget(covariant PropertyCarousel oldWidget) {
    super.didUpdateWidget(oldWidget);
    WidgetsBinding.instance.addPostFrameCallback((_) => _updateScrollHint());
  }

  @override
  void dispose() {
    _scroll.removeListener(_updateScrollHint);
    _scroll.dispose();
    super.dispose();
  }

  void _updateScrollHint() {
    if (!mounted || !_scroll.hasClients) return;
    final position = _scroll.position;
    final canScroll = position.maxScrollExtent - position.pixels > 0.5;
    if (canScroll != _canScrollRight) {
      setState(() => _canScrollRight = canScroll);
    }
  }

  Widget _buildScroll(BuildContext context) {
    return ScrollConfiguration(
      behavior: ScrollConfiguration.of(context)
          .copyWith(overscroll: false, scrollbars: false),
      child: SingleChildScrollView(
        controller: _scroll,
        scrollDirection: Axis.horizontal,
        physics: const ClampingScrollPhysics(),
        child: Row(mainAxisSize: MainAxisSize.min, children: widget.children),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final scroll = _buildScroll(context);
    final body = SizedBox(
      key: widget.carouselKey,
      height: 40,
      child: ShaderMask(
        key: widget.fadeKey,
        blendMode: BlendMode.dstIn,
        shaderCallback: (bounds) => _canScrollRight
            ? const LinearGradient(
                begin: Alignment.centerLeft,
                end: Alignment.centerRight,
                colors: [Colors.white, Colors.white, Colors.transparent],
                stops: [0.0, 0.86, 1.0],
              ).createShader(bounds)
            : const LinearGradient(colors: [Colors.white, Colors.white])
                  .createShader(bounds),
        child: scroll,
      ),
    );
    final switchKey = widget.switchKey;
    if (switchKey == null) return body;
    return KeyedSubtree(key: switchKey, child: body);
  }
}
