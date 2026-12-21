import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../core/theme.dart';
import '../../domain/session.dart';

/// Écran bloquant affiché quand le démarrage strict GPU/zéro-copie échoue.
///
/// Aucun document n'est ouvert et aucun repli CPU/readback n'est proposé :
/// l'utilisateur voit la raison exacte et peut réessayer ou quitter.
class StartupErrorScreen extends StatelessWidget {
  const StartupErrorScreen({
    super.key,
    required this.failure,
    this.onRetry,
  });

  final StartupFailure failure;

  /// Relance le démarrage ; bouton masqué si nul.
  final Future<void> Function()? onRetry;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Scaffold(
      key: const ValueKey('startup-error-screen'),
      backgroundColor: Pal.bg,
      body: SafeArea(
        child: Center(
          child: SingleChildScrollView(
            padding: const EdgeInsets.all(Gaps.xl),
            child: ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: 560),
              child: Container(
                padding: const EdgeInsets.all(Gaps.xl),
                decoration: BoxDecoration(
                  color: Pal.surface,
                  borderRadius: BorderRadius.circular(Radii.l),
                  border: Border.all(color: Pal.border),
                ),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Row(
                      children: [
                        const Icon(
                          Icons.error_outline,
                          color: Pal.danger,
                          size: 28,
                        ),
                        const SizedBox(width: Gaps.m),
                        Expanded(
                          child: Text(
                            failure.title,
                            style: theme.textTheme.titleLarge,
                            key: const ValueKey('startup-error-title'),
                          ),
                        ),
                      ],
                    ),
                    const SizedBox(height: Gaps.l),
                    Text(
                      failure.message,
                      style: theme.textTheme.bodyMedium?.copyWith(
                        color: Pal.text,
                      ),
                      key: const ValueKey('startup-error-message'),
                    ),
                    const SizedBox(height: Gaps.l),
                    Text(
                      'Raison : ${failure.reason}',
                      style: theme.textTheme.bodySmall?.copyWith(
                        color: Pal.warn,
                      ),
                      key: const ValueKey('startup-error-reason'),
                    ),
                    if (failure.detail != null &&
                        failure.detail!.isNotEmpty) ...[
                      const SizedBox(height: Gaps.s),
                      Container(
                        width: double.infinity,
                        padding: const EdgeInsets.all(Gaps.m),
                        decoration: BoxDecoration(
                          color: Pal.surfaceAlt,
                          borderRadius: BorderRadius.circular(Radii.s),
                          border: Border.all(color: Pal.borderSoft),
                        ),
                        child: SelectableText(
                          failure.detail!,
                          style: theme.textTheme.bodySmall?.copyWith(
                            color: Pal.textDim,
                          ),
                          key: const ValueKey('startup-error-detail'),
                        ),
                      ),
                    ],
                    const SizedBox(height: Gaps.xl),
                    Wrap(
                      spacing: Gaps.m,
                      runSpacing: Gaps.s,
                      children: [
                        if (onRetry != null)
                          FilledButton.icon(
                            key: const ValueKey('startup-error-retry'),
                            onPressed: () => onRetry!(),
                            icon: const Icon(Icons.refresh),
                            label: const Text('Réessayer'),
                          ),
                        OutlinedButton.icon(
                          key: const ValueKey('startup-error-quit'),
                          onPressed: () => SystemNavigator.pop(),
                          icon: const Icon(Icons.close),
                          label: const Text('Quitter'),
                        ),
                      ],
                    ),
                    const SizedBox(height: Gaps.m),
                    const Text(
                      'Pixelity ne bascule pas silencieusement sur un rendu '
                      'CPU/readback : cet appareil doit fournir un GPU Vulkan '
                      'et la présentation zéro-copie.',
                      style: TextStyle(color: Pal.textFaint, fontSize: 11.5),
                    ),
                  ],
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
