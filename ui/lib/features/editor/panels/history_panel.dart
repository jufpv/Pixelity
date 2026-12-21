import 'package:material_ui/material_ui.dart';

import '../../../core/theme.dart';
import '../../../core/widgets.dart';
import '../../../domain/session.dart';

class HistoryPanel extends StatelessWidget {
  const HistoryPanel({super.key, required this.session, this.onClose});

  final PixelitySession session;
  final VoidCallback? onClose;

  @override
  Widget build(BuildContext context) {
    return Column(
      children: [
        PanelHeader(
          title: 'Historique',
          subtitle: '${session.history.length} états · annulation bornée à ${session.undoDepth}',
          onClose: onClose,
          actions: [
            IconAction(
              icon: Icons.undo,
              tooltip: 'Annuler',
              onPressed: session.canUndo ? session.undo : null,
            ),
            IconAction(
              icon: Icons.redo,
              tooltip: 'Rétablir',
              onPressed: session.canRedo ? session.redo : null,
            ),
          ],
        ),
        const Divider(height: 1),
        Expanded(
          child: ListView.builder(
            padding: const EdgeInsets.symmetric(vertical: 4),
            itemCount: session.history.length,
            itemBuilder: (context, i) {
              final entry = session.history[i];
              final active = i == session.historyIndex;
              final future = i > session.historyIndex;
              return InkWell(
                onTap: () => session.jumpHistory(i),
                child: Container(
                  margin: const EdgeInsets.symmetric(horizontal: 6, vertical: 1),
                  padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 7),
                  decoration: BoxDecoration(
                    color: active ? Pal.accentSoft : Colors.transparent,
                    borderRadius: BorderRadius.circular(Radii.s),
                    border: Border.all(color: active ? Pal.accent.withValues(alpha: 0.5) : Colors.transparent),
                  ),
                  child: Row(
                    children: [
                      Icon(
                        entry.icon,
                        size: 14,
                        color: active ? Pal.accent : (future ? Pal.textFaint : Pal.textDim),
                      ),
                      const SizedBox(width: 9),
                      Expanded(
                        child: Text(
                          entry.label,
                          style: TextStyle(
                            fontSize: 12,
                            color: future ? Pal.textFaint : (active ? Pal.text : Pal.textDim),
                            fontWeight: active ? FontWeight.w600 : FontWeight.w400,
                          ),
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                        ),
                      ),
                      Text(
                        '${i + 1}',
                        style: const TextStyle(fontSize: 10, color: Pal.textFaint, fontFeatures: [FontFeature.tabularFigures()]),
                      ),
                    ],
                  ),
                ),
              );
            },
          ),
        ),
        const Divider(height: 1),
        Padding(
          padding: const EdgeInsets.symmetric(horizontal: Gaps.s, vertical: 4),
          child: Row(
            children: [
              Text(
                'Étape ${session.historyIndex + 1} / ${session.history.length}',
                style: const TextStyle(fontSize: 11, color: Pal.textDim),
              ),
              const Spacer(),
              IconAction(
                icon: Icons.history_toggle_off,
                tooltip: 'État initial',
                onPressed: session.history.isEmpty ? null : () => session.jumpHistory(0),
              ),
              IconAction(
                icon: Icons.last_page,
                tooltip: 'État le plus récent',
                onPressed: session.history.isEmpty ? null : () => session.jumpHistory(session.history.length - 1),
              ),
            ],
          ),
        ),
      ],
    );
  }
}
