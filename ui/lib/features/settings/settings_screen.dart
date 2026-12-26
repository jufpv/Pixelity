import 'package:material_ui/material_ui.dart';

import '../../core/app_info.dart';
import '../../core/choice_pill.dart';
import '../../core/l10n.dart';
import '../../core/theme.dart';
import '../../core/widgets.dart';
import '../../domain/catalog.dart' as catalog;
import '../../domain/session.dart';

class SettingsScreen extends StatelessWidget {
  const SettingsScreen({super.key, required this.session});

  final PixelitySession session;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final l10n = AppStrings.forLanguage(session.language);
        return AppStringsScope(
          strings: l10n,
          child: Scaffold(
            backgroundColor: Pal.bg,
            body: SafeArea(
              child: Center(
                child: SizedBox(
                  width: 760,
                  child: Column(
                    children: [
                      _Header(
                        strings: l10n,
                        onBack: () => Navigator.of(context).maybePop(),
                      ),
                      const Divider(height: 1),
                      Expanded(
                        child: ListView(
                          padding: const EdgeInsets.only(bottom: Gaps.xl),
                          children: [
                            SectionTitle(l10n.t('sectionGeneral')),
                            ChoiceRow(
                              label: l10n.t('settingTheme'),
                              options: const ['Sombre', 'Clair', 'Système'],
                              labels: {
                                'Sombre': l10n.t('themeDark'),
                                'Clair': l10n.t('themeLight'),
                                'Système': l10n.t('themeSystem'),
                              },
                              value: session.themeName,
                              onChanged: session.setThemeName,
                            ),
                            ChoiceRow(
                              label: l10n.t('settingLanguage'),
                              options: const ['Français', 'English', 'Español'],
                              value: session.language,
                              onChanged: session.setLanguage,
                            ),
                            ToggleRow(
                              label: l10n.t('settingAutosave'),
                              hint: l10n.t('settingAutosaveHint'),
                              value: session.autosave,
                              onChanged: session.setAutosave,
                            ),
                            if (session.autosave)
                              SliderRow(
                                label: l10n.t('settingAutosaveInterval'),
                                value: session.autosaveSeconds.toDouble(),
                                min: 15,
                                max: 300,
                                step: 15,
                                display: '${session.autosaveSeconds} s',
                                defaultValue: 60,
                                onChanged: (v) =>
                                    session.setAutosaveSeconds(v.round()),
                              ),
                            SectionTitle(l10n.t('sectionEditing')),
                            SliderRow(
                              label: l10n.t('settingUndoDepth'),
                              value: session.undoDepth.toDouble(),
                              min: 20,
                              max: 500,
                              step: 10,
                              display: l10n.format('settingUndoDepthValue', {
                                'n': '${session.undoDepth}',
                              }),
                              defaultValue: 200,
                              onChanged: (v) => session.setUndoDepth(v.round()),
                            ),
                            ChoiceRow(
                              label: l10n.t('settingInterpolation'),
                              options: const [
                                'Plus proche voisin',
                                'Bilinéaire',
                                'Bicubique',
                                'Lanczos',
                              ],
                              labels: {
                                'Plus proche voisin': l10n.t('interpNearest'),
                                'Bilinéaire': l10n.t('interpBilinear'),
                                'Bicubique': l10n.t('interpBicubic'),
                                'Lanczos': l10n.t('interpLanczos'),
                              },
                              value: session.interpolation,
                              onChanged: session.setInterpolation,
                            ),
                            ToggleRow(
                              label: l10n.t('settingBrushCursor'),
                              hint: l10n.t('settingBrushCursorHint'),
                              value: session.brushCursor,
                              onChanged: session.setBrushCursor,
                            ),
                            SectionTitle(l10n.t('sectionCanvas')),
                            ToggleRow(
                              label: l10n.t('settingRulers'),
                              value: session.showRulers,
                              onChanged: (_) => session.toggleRulers(),
                            ),
                            ToggleRow(
                              label: l10n.t('settingGrid'),
                              value: session.showGrid,
                              onChanged: (_) => session.toggleGrid(),
                            ),
                            ToggleRow(
                              label: l10n.t('settingGuides'),
                              value: session.showGuides,
                              onChanged: (_) => session.toggleGuides(),
                            ),
                            ToggleRow(
                              label: l10n.t('settingSnap'),
                              value: session.snapEnabled,
                              onChanged: (_) => session.toggleSnap(),
                            ),
                            SectionTitle(l10n.t('sectionWorkspace')),
                            ChoiceRow(
                              label: l10n.t('settingToolRail'),
                              options: const ['Gauche', 'Droite'],
                              labels: {
                                'Gauche': l10n.t('railLeft'),
                                'Droite': l10n.t('railRight'),
                              },
                              value: session.toolRailSide,
                              onChanged: session.setToolRailSide,
                            ),
                            ToggleRow(
                              label: l10n.t('settingCompactPanels'),
                              hint: l10n.t('settingCompactPanelsHint'),
                              value: session.compactPanels,
                              onChanged: session.setCompactPanels,
                            ),
                            const SizedBox(height: Gaps.s),
                            Padding(
                              padding: const EdgeInsets.symmetric(
                                horizontal: Gaps.m,
                              ),
                              child: ChoicePillWrap(
                                options: catalog.workspacePresets,
                                value: session.workspace,
                                onChanged: session.setWorkspace,
                              ),
                            ),
                            SectionTitle(l10n.t('sectionStorage')),
                            ActionRow(
                              key: const ValueKey('settings-working-folder'),
                              label: l10n.t('settingWorkingFolder'),
                              hint: l10n.t('settingWorkingFolderHint'),
                              icon: Icons.folder_outlined,
                              onTap: () => showToast(
                                context,
                                l10n.t('workingFolderUnavailable'),
                              ),
                            ),
                            ActionRow(
                              key: const ValueKey('settings-preview-cache'),
                              label: l10n.t('settingPreviewCache'),
                              hint: l10n.t('settingPreviewCacheHint'),
                              icon: Icons.cleaning_services_outlined,
                              onTap: () => showToast(
                                context,
                                l10n.t('previewCacheUnavailable'),
                              ),
                            ),
                            ActionRow(
                              key: const ValueKey('settings-import-export'),
                              label: l10n.t('settingImportExport'),
                              hint: l10n.t('settingImportExportHint'),
                              icon: Icons.import_export,
                              onTap: () => showToast(
                                context,
                                l10n.t('settingImportExportUnavailable'),
                              ),
                            ),
                            SectionTitle(l10n.t('sectionAbout')),
                            _AboutCard(
                              diagnostics: session.rendererDiagnostics,
                              strings: l10n,
                            ),
                            const SizedBox(height: Gaps.m),
                            Padding(
                              padding: const EdgeInsets.symmetric(
                                horizontal: Gaps.m,
                              ),
                              child: Text(
                                l10n.t('settingsAboutNotice'),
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
      },
    );
  }
}

class _Header extends StatelessWidget {
  const _Header({required this.onBack, required this.strings});
  final VoidCallback onBack;
  final AppStrings strings;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.all(Gaps.m),
      child: Row(
        children: [
          IconButton(
            onPressed: onBack,
            tooltip: strings.t('back'),
            constraints: const BoxConstraints(minWidth: 48, minHeight: 48),
            padding: EdgeInsets.zero,
            icon: const Icon(Icons.arrow_back, size: 18),
          ),
          const SizedBox(width: Gaps.xs),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  strings.t('preferences'),
                  style: Theme.of(context).textTheme.titleMedium,
                ),
                Text(
                  strings.t('preferencesSubtitle'),
                  style: Theme.of(context).textTheme.bodySmall
                      ?.copyWith(fontSize: 11),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

class _AboutCard extends StatelessWidget {
  const _AboutCard({required this.diagnostics, required this.strings});

  final RendererDiagnostics diagnostics;
  final AppStrings strings;

  @override
  Widget build(BuildContext context) {
    return Container(
      key: const ValueKey('settings-about-card'),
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
                  gradient: const LinearGradient(
                    colors: [Pal.accent, Pal.good],
                  ),
                  borderRadius: BorderRadius.circular(Radii.s),
                ),
                child: const Icon(
                  Icons.layers_outlined,
                  size: 18,
                  color: Colors.white,
                ),
              ),
              const SizedBox(width: Gaps.m),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    const Text(
                      appName,
                      style: TextStyle(
                        fontSize: 14,
                        fontWeight: FontWeight.w600,
                      ),
                    ),
                    Text(
                      '$appVersion · ${strings.t('aboutEngineSummary')}',
                      key: const ValueKey('about-version-summary'),
                      style: const TextStyle(fontSize: 11, color: Pal.textDim),
                    ),
                  ],
                ),
              ),
              const BadgeTag('PIXELITY', color: Pal.good),
            ],
          ),
          const SizedBox(height: Gaps.m),
          Text(
            strings.t('aboutDescription'),
            style: const TextStyle(
              fontSize: 11.5,
              color: Pal.textDim,
              height: 1.4,
            ),
          ),
          const Divider(height: Gaps.l),
          InfoRow(
            strings.t('aboutEngineLabel'),
            strings.t('aboutEngineValue'),
            fontSize: 11,
            labelColor: Pal.textFaint,
            valueColor: Pal.textDim,
          ),
          InfoRow(
            strings.t('aboutRenderLabel'),
            diagnostics.summary,
            key: const ValueKey('about-renderer-summary'),
            fontSize: 11,
            labelColor: Pal.textFaint,
            valueColor: Pal.textDim,
          ),
          InfoRow(
            strings.t('aboutInterfaceLabel'),
            strings.t('aboutInterfaceValue'),
            fontSize: 11,
            labelColor: Pal.textFaint,
            valueColor: Pal.textDim,
          ),
          InfoRow(
            strings.t('aboutPaletteLabel'),
            strings.t('aboutPaletteValue'),
            fontSize: 11,
            labelColor: Pal.textFaint,
            valueColor: Pal.textDim,
          ),
          InfoRow(
            strings.t('aboutLicenseLabel'),
            strings.t('aboutLicenseValue'),
            fontSize: 11,
            labelColor: Pal.textFaint,
            valueColor: Pal.textDim,
          ),
        ],
      ),
    );
  }
}
