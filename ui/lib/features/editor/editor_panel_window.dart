import 'package:material_ui/material_ui.dart';

import '../../core/floating_panel_host.dart';
import '../../domain/session.dart';
import 'panels/adjustments_panel.dart';
import 'panels/auto_actions_panel.dart';
import 'panels/effects_panel.dart';
import 'panels/history_panel.dart';
import 'panels/style_panel.dart';
import 'panels/text_panel.dart';
import 'text_tool_controller.dart';
import 'tool_settings_panel.dart';

/// Panneaux de l'éditeur hébergés dans la même fenêtre flottante que le
/// sélecteur de couleur et le type de pinceau : carte opaque centrée,
/// déplaçable, avec transition d'ouverture et de fermeture.
class EditorPanelWindow extends StatefulWidget {
  const EditorPanelWindow({
    super.key,
    required this.panelId,
    required this.session,
    required this.onClosed,
    this.textController,
  });

  /// Identifiant du panneau : `Effets`, `Styles`, `Automatique`, `Réglages`,
  /// `Texte`, `Historique` ou `Outil` (réglages de l'outil actif).
  final String panelId;

  final PixelitySession session;
  final VoidCallback onClosed;

  /// Contrôleur partagé avec le canevas pour focaliser le champ de contenu.
  final TextToolController? textController;

  @override
  State<EditorPanelWindow> createState() => _EditorPanelWindowState();
}

class _EditorPanelWindowState extends State<EditorPanelWindow> {
  final FloatingPanelHostController _host = FloatingPanelHostController();

  void _close() => _host.close(fallback: widget.onClosed);

  Widget _panel() {
    final session = widget.session;
    final onClose = _close;
    return switch (widget.panelId) {
      'Effets' => EffectsPanel(session: session, onClose: onClose),
      'Styles' => StylePanel(session: session, onClose: onClose),
      'Automatique' => AutoActionsPanel(session: session, onClose: onClose),
      'Réglages' => AdjustmentsPanel(session: session, onClose: onClose),
      'Texte' => TextPanel(
        session: session,
        onClose: onClose,
        controller: widget.textController,
      ),
      'Historique' => HistoryPanel(session: session, onClose: onClose),
      _ => ToolSettingsPanel(session: session, onClose: onClose),
    };
  }

  @override
  Widget build(BuildContext context) {
    return FloatingPanelHost(
      controller: _host,
      windowKey: ValueKey('photo-panel-sheet-${widget.panelId}'),
      onDismissed: widget.onClosed,
      child: ListenableBuilder(
        listenable: widget.session,
        builder: (context, _) => _panel(),
      ),
    );
  }
}
