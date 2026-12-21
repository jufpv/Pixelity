import '../../data/mock_session.dart';
import '../../domain/session.dart';

/// Session inerte qui porte uniquement un échec de démarrage bloquant.
///
/// Elle n'est jamais utilisée comme session fonctionnelle : `PixelityApp`
/// détecte [startupFailure] et affiche l'écran d'erreur strict à la place des
/// documents. L'héritage de `MockSession` ne sert qu'à satisfaire le contrat
/// abstrait sans dupliquer des dizaines de méthodes ; aucune capacité de
/// rendu/repli n'est exposée à l'interface.
class StartupFailureSession extends MockSession {
  StartupFailureSession(this.startupFailure);

  @override
  final StartupFailure startupFailure;
}
