import 'package:material_ui/material_ui.dart';

import '../../core/theme.dart';
import '../../core/widgets.dart';
import '../../domain/catalog.dart' as catalog;
import '../../domain/session.dart';

class SettingsScreen extends StatelessWidget {
  const SettingsScreen({super.key, required this.session});

  final ImaginSession session;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) => Scaffold(
        backgroundColor: Pal.bg,
        body: SafeArea(
          child: Center(
            child: SizedBox(
              width: 760,
              child: Column(
                children: [
                  _Header(onBack: () => Navigator.of(context).maybePop()),
                  const Divider(height: 1),
                  Expanded(
                    child: ListView(
                      padding: const EdgeInsets.only(bottom: Gaps.xl),
                      children: [
                        const SectionTitle('Général'),
                        ChoiceRow(
                          label: 'Thème',
                          options: const ['Sombre', 'Clair', 'Système'],
                          value: session.themeName,
                          onChanged: session.setThemeName,
                        ),
                        ChoiceRow(
                          label: 'Langue',
                          options: const ['Français', 'English'],
                          value: session.language,
                          onChanged: session.setLanguage,
                        ),
                        ToggleRow(
                          label: 'Sauvegarde automatique',
                          hint: 'Journal de reprise après fermeture brutale',
                          value: session.autosave,
                          onChanged: session.setAutosave,
                        ),
                        if (session.autosave)
                          SliderRow(
                            label: 'Intervalle de sauvegarde',
                            value: session.autosaveSeconds.toDouble(),
                            min: 15,
                            max: 300,
                            step: 15,
                            display: '${session.autosaveSeconds} s',
                            defaultValue: 60,
                            onChanged: (v) => session.setAutosaveSeconds(v.round()),
                          ),
                        const SectionTitle('Édition'),
                        SliderRow(
                          label: 'Profondeur d\'annulation',
                          value: session.undoDepth.toDouble(),
                          min: 20,
                          max: 500,
                          step: 10,
                          display: '${session.undoDepth} états',
                          defaultValue: 200,
                          onChanged: (v) => session.setUndoDepth(v.round()),
                        ),
                        ChoiceRow(
                          label: 'Interpolation d\'affichage',
                          options: const ['Plus proche voisin', 'Bilinéaire', 'Bicubique', 'Lanczos'],
                          value: session.interpolation,
                          onChanged: session.setInterpolation,
                        ),
                        ToggleRow(
                          label: 'Curseur pinceau visible',
                          hint: 'Cercle de taille sur le canevas',
                          value: session.brushCursor,
                          onChanged: session.setBrushCursor,
                        ),
                        const SectionTitle('Canevas et repères'),
                        ToggleRow(label: 'Règles', value: session.showRulers, onChanged: (_) => session.toggleRulers()),
                        ToggleRow(label: 'Grille', value: session.showGrid, onChanged: (_) => session.toggleGrid()),
                        ToggleRow(label: 'Repères', value: session.showGuides, onChanged: (_) => session.toggleGuides()),
                        ToggleRow(label: 'Magnétisme', value: session.snapEnabled, onChanged: (_) => session.toggleSnap()),
                        const SectionTitle('Espace de travail'),
                        ChoiceRow(
                          label: 'Position de la barre d\'outils',
                          options: const ['Gauche', 'Droite'],
                          value: session.toolRailSide,
                          onChanged: session.setToolRailSide,
                        ),
                        ToggleRow(
                          label: 'Panneaux compacts',
                          hint: 'Densité d\'information réduite',
                          value: session.compactPanels,
                          onChanged: session.setCompactPanels,
                        ),
                        const SizedBox(height: Gaps.s),
                        Padding(
                          padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
                          child: Wrap(
                            spacing: Gaps.xs,
                            runSpacing: Gaps.xs,
                            children: [
                              for (final w in catalog.workspacePresets)
                                ChoiceChip(
                                  label: Text(w),
                                  selected: w == session.workspace,
                                  onSelected: (_) => session.setWorkspace(w),
                                  showCheckmark: false,
                                  labelStyle: TextStyle(fontFamily: UiFont.family, fontSize: 11, color: w == session.workspace ? Colors.white : Pal.textDim),
                                  backgroundColor: Pal.surfaceAlt,
                                  selectedColor: Pal.accent,
                                  side: BorderSide(color: w == session.workspace ? Pal.accent : Pal.border),
                                  shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(Radii.pill)),
                                  visualDensity: VisualDensity.compact,
                                ),
                            ],
                          ),
                        ),
                        const SectionTitle('Stockage'),
                        ActionRow(
                          label: 'Dossier de travail',
                          hint: 'Stockage interne de l\'application',
                          icon: Icons.folder_outlined,
                          onTap: () => showToast(context, 'Sélecteur de dossier — M2'),
                        ),
                        ActionRow(
                          label: 'Cache des aperçus',
                          hint: 'À recalculer si les vignettes semblent obsolètes',
                          icon: Icons.cleaning_services_outlined,
                          onTap: () => showToast(context, 'Cache vidé (simulation)'),
                        ),
                        ActionRow(
                          label: 'Importer / exporter les préférences',
                          hint: '.imgnconfig',
                          icon: Icons.import_export,
                          onTap: () => showToast(context, 'Import / export de configuration — M2'),
                        ),
                        const SectionTitle('À propos'),
                        _AboutCard(),
                        const SizedBox(height: Gaps.m),
                        Padding(
                          padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
                          child: Text(
                            'ImagIN est un projet indépendant, non affilié à Apple. '
                            'Aucun code, asset ou format propriétaire n\'est utilisé.',
                            style: Theme.of(context).textTheme.bodySmall,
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
      ),
    );
  }
}

class _Header extends StatelessWidget {
  const _Header({required this.onBack});
  final VoidCallback onBack;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.all(Gaps.m),
      child: Row(
        children: [
          IconButton(
            onPressed: onBack,
            icon: const Icon(Icons.arrow_back, size: 18),
            visualDensity: VisualDensity.compact,
          ),
          const SizedBox(width: Gaps.xs),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text('Préférences', style: Theme.of(context).textTheme.titleMedium),
                Text('Comportement de l\'éditeur et de l\'interface', style: Theme.of(context).textTheme.bodySmall?.copyWith(fontSize: 11)),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

class _AboutCard extends StatelessWidget {
  @override
  Widget build(BuildContext context) {
    return Container(
      margin: const EdgeInsets.symmetric(horizontal: Gaps.m),
      padding: const EdgeInsets.all(Gaps.m),
      decoration: BoxDecoration(
        color: Pal.surface,
        borderRadius: BorderRadius.circular(Radii.m),
        border: Border.all(color: Pal.border),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Container(
                width: 34,
                height: 34,
                decoration: BoxDecoration(
                  gradient: const LinearGradient(colors: [Pal.accent, Pal.good]),
                  borderRadius: BorderRadius.circular(Radii.s),
                ),
                child: const Icon(Icons.layers_outlined, size: 18, color: Colors.white),
              ),
              const SizedBox(width: Gaps.m),
              const Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text('ImagIN', style: TextStyle(fontSize: 14, fontWeight: FontWeight.w600)),
                    Text('0.1.7 · M1 — interface complète', style: TextStyle(fontSize: 11, color: Pal.textDim)),
                  ],
                ),
              ),
              const BadgeTag('CLEAN ROOM', color: Pal.good),
            ],
          ),
          const SizedBox(height: Gaps.m),
          const Text(
            'Cœur Rust (architecture hexagonale) et interface Flutter. '
            'Cible Android puis macOS. Les panneaux sont générés à partir de descripteurs, '
            'ce qui permettra de brancher le moteur sans réécrire l\'UI.',
            style: TextStyle(fontSize: 11.5, color: Pal.textDim, height: 1.4),
          ),
          const Divider(height: Gaps.l),
          const _CreditRow('Moteur', 'Rust · wgpu · tiny-skia · lcms2 · cosmic-text'),
          const _CreditRow('Interface', 'Flutter 3.50 · Material 3'),
          const _CreditRow('Palette et typographie', 'créations originales du projet'),
          const _CreditRow('Licence', 'à définir (voir docs/PLAN.md, décision D3)'),
        ],
      ),
    );
  }
}

class _CreditRow extends StatelessWidget {
  const _CreditRow(this.label, this.value);
  final String label;
  final String value;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 2),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          SizedBox(width: 150, child: Text(label, style: const TextStyle(fontSize: 11, color: Pal.textFaint))),
          Expanded(child: Text(value, style: const TextStyle(fontSize: 11, color: Pal.textDim))),
        ],
      ),
    );
  }
}
