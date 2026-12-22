import 'package:material_ui/material_ui.dart';

import 'theme.dart';

/// Active l'affichage des libellés latéraux à gauche des boutons de pilule.
///
/// Les libellés sont rendus dans l'overlay, hors du clip des pilules, et sont
/// totalement transparents aux interactions (aucun clic/touché intercepté).
class PillLabelScope extends InheritedWidget {
  const PillLabelScope({super.key, this.enabled = true, required super.child});

  final bool enabled;

  static bool enabledOf(BuildContext context) =>
      context.dependOnInheritedWidgetOfExactType<PillLabelScope>()?.enabled ??
      false;

  @override
  bool updateShouldNotify(covariant PillLabelScope oldWidget) =>
      oldWidget.enabled != enabled;
}

/// Associe un libellé latéral à [child] sans modifier sa mise en page ni ses
/// interactions.
class PillSideLabelWrapper extends StatefulWidget {
  const PillSideLabelWrapper({
    super.key,
    required this.label,
    required this.child,
  });

  final String label;
  final Widget child;

  @override
  State<PillSideLabelWrapper> createState() => _PillSideLabelWrapperState();
}

class _PillSideLabelWrapperState extends State<PillSideLabelWrapper> {
  final OverlayPortalController _portal = OverlayPortalController();
  final LayerLink _link = LayerLink();

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted && !_portal.isShowing) _portal.show();
    });
  }

  @override
  Widget build(BuildContext context) {
    return OverlayPortal(
      controller: _portal,
      overlayChildBuilder: (context) => IgnorePointer(
        child: Align(
          alignment: Alignment.topLeft,
          child: CompositedTransformFollower(
            link: _link,
            showWhenUnlinked: false,
            targetAnchor: Alignment.centerLeft,
            followerAnchor: Alignment.centerRight,
            offset: const Offset(-8, 0),
            child: _PillSideLabel(text: widget.label),
          ),
        ),
      ),
      child: CompositedTransformTarget(link: _link, child: widget.child),
    );
  }
}

/// Texte blanc sans fond, détouré d'une ombre sombre pour rester lisible sur
/// un canevas clair ou blanc.
class _PillSideLabel extends StatelessWidget {
  const _PillSideLabel({required this.text});

  final String text;

  @override
  Widget build(BuildContext context) {
    return Text(
      text,
      maxLines: 1,
      softWrap: false,
      style: const TextStyle(
        fontFamily: UiFont.family,
        fontSize: 11.5,
        fontWeight: FontWeight.w600,
        height: 1.1,
        color: Colors.white,
        shadows: [
          Shadow(color: Color(0xF2000000), blurRadius: 2),
          Shadow(color: Color(0xE6000000), blurRadius: 3, offset: Offset(0, 1)),
          Shadow(color: Color(0xCC000000), blurRadius: 6),
        ],
      ),
    );
  }
}
