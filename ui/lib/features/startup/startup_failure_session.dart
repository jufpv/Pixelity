import '../../domain/session.dart';

/// Session inerte qui porte uniquement un échec de démarrage bloquant.
///
/// Elle n'est jamais utilisée comme session fonctionnelle : `PixelityApp`
/// détecte [startupFailure] et affiche l'écran d'erreur à la place des
/// documents. Les membres du contrat non utilisés par cet écran ne sont
/// jamais appelés ; ils lèvent une erreur claire via [noSuchMethod] plutôt que
/// d'exposer un repli fonctionnel caché.
class StartupFailureSession extends PixelitySessionBase {
  StartupFailureSession(this.startupFailure);

  @override
  final StartupFailure startupFailure;

  @override
  String get language => 'Français';

  @override
  String get themeName => 'Sombre';

  @override
  String get activeToolId => 'hand';

  @override
  dynamic noSuchMethod(Invocation invocation) {
    throw UnsupportedError(
      'StartupFailureSession est inerte : ${invocation.memberName}',
    );
  }
}
