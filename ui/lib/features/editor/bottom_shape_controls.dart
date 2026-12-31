import 'package:material_ui/material_ui.dart';

import '../../core/boolean_icons.dart';
import '../../core/pill.dart';
import '../../domain/models.dart';
import '../../domain/session.dart';
import 'bottom_pill_layout.dart';
import 'vector_tools.dart';

/// Pilule « Opérations booléennes » de l'outil Sélection de calque : union,
/// soustraction, intersection et exclusion entre le calque actif (Vecteur ou
/// Pixel) et le calque compatible situé en dessous.
class BottomShapeBooleanControls extends StatelessWidget {
  const BottomShapeBooleanControls({super.key, required this.session});

  final PixelitySession session;

  static const List<(String, IconData, String)> _actions = [
    ('union', Icons.join_full, 'Union'),
    ('subtract', Icons.circle_outlined, 'Soustraction'),
    ('intersect', Icons.join_inner, 'Intersection'),
    ('exclude', Icons.circle_outlined, 'Exclusion'),
  ];

  void _run(BuildContext context, String operation) {
    final ok = applyBooleanOperation(session, operation);
    if (ok) return;
    final selected = session.selectedLayer;
    final validSelection =
        selected != null &&
        (selected.kind == LayerKind.raster ||
            (selected.kind == LayerKind.vector && selected.vector != null));
    final message = !validSelection
        ? 'Sélectionnez un calque vectoriel ou pixel'
        : 'Aucun calque vectoriel ou pixel en dessous dans la pile';
    showVectorToast(context, message);
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        return BottomPillLayout(
          children: [
            for (final (id, icon, label) in _actions)
              SizedBox(
                width: 40,
                child: PillButton(
                  key: ValueKey('vector-boolean-$id'),
                  icon: icon,
                  iconBuilder: switch (id) {
                    'subtract' => (color) => BooleanSubtractIcon(
                      size: 18,
                      color: color,
                    ),
                    'exclude' => (color) => BooleanExclusionIcon(
                      size: 18,
                      color: color,
                    ),
                    _ => null,
                  },
                  tooltip: label,
                  active: false,
                  onTap: () => _run(context, id),
                ),
              ),
          ],
        );
      },
    );
  }
}
