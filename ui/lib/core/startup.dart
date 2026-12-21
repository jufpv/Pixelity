import 'package:material_ui/material_ui.dart';

import '../data/platform_io.dart';
import '../domain/session.dart';

/// Prépare le stockage local et tente de reprendre l'autosave au démarrage.
///
/// Renvoie `true` si une session précédente a été récupérée. Sans répertoire
/// de stockage (web, tests sans canal) ou si la session ne signale rien, la
/// fonction renvoie `false` sans modifier l'état.
Future<bool> initializeSessionStorage(
  PixelitySession session, {
  PlatformIo? platformIo,
}) async {
  final io = platformIo ?? PlatformIo.instance;
  try {
    final dir = await io.getStorageDir();
    if (dir == null || dir.isEmpty) return false;
    await session.configureStorage(dir);
    return await session.recoverAutosave();
  } catch (error, stackTrace) {
    debugPrint('Initialisation du stockage impossible : $error');
    debugPrintStack(stackTrace: stackTrace);
    return false;
  }
}
