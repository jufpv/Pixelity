import 'package:material_ui/material_ui.dart';

import '../domain/session.dart';
import '../src/rust/api.dart' as rust;
import '../src/rust/frb_generated.dart';
import 'ffi_session.dart';
import 'mock_session.dart';

/// Ouvre la session de l'application.
///
/// Tente d'abord le cœur Rust (`flutter_rust_bridge`), puis retombe sur la
/// session locale de démonstration si le pont est indisponible : web, biblio
/// native absente ou contrat incompatible. L'interface reste identique.
Future<ImaginSession> createAppSession() async {
  try {
    await RustLib.init();
    final version = rust.apiVersion();
    if (version != '0.3.0') {
      throw StateError('Contrat FFI incompatible : $version');
    }
    debugPrint('Cœur Rust actif — contrat $version');
    return await FfiSession.create();
  } catch (error, stackTrace) {
    debugPrint('Pont Rust indisponible, repli sur MockSession : $error');
    debugPrintStack(stackTrace: stackTrace);
    return MockSession();
  }
}
