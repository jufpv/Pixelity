import 'dart:async';
import 'dart:typed_data';

import 'package:material_ui/material_ui.dart';

import '../../../domain/model_digest.dart';
import '../../../domain/models.dart';
import '../../../domain/session.dart';

class _ThumbnailEntry {
  int? signature;
  Uint8List? bytes;
  bool loaded = false;
  int token = 0;
  int? loadingSignature;
}

/// Cache différé des vignettes de calques.
///
/// Les aperçus ne sont pas temps réel : le premier affichage est demandé
/// immédiatement, puis toute modification est regroupée derrière un debounce.
/// Pendant le calcul, la vignette précédente reste affichée (pas de clignote),
/// et une réponse devenue obsolète est ignorée.
class LayerThumbnailCache extends ChangeNotifier {
  LayerThumbnailCache({
    this.debounce = const Duration(milliseconds: 200),
    this.size = 128,
  });

  final Duration debounce;
  final int size;

  final Map<String, _ThumbnailEntry> _entries = {};
  final Set<String> _pending = {};
  final Set<String> _immediate = {};
  Timer? _timer;
  bool _immediateScheduled = false;
  PixelitySession? _session;
  bool _disposed = false;

  Uint8List? bytesFor(String layerId) => _entries[layerId]?.bytes;

  /// Observe l'état courant des calques et planifie les vignettes manquantes
  /// ou modifiées. Appelable à chaque build sans effet si rien n'a changé.
  void sync(PixelitySession session) {
    if (_disposed) return;
    final layers = session.layers;
    final ids = <String>{for (final layer in layers) layer.id};
    _entries.removeWhere((id, entry) {
      if (ids.contains(id)) return false;
      entry.token++;
      return true;
    });
    var changed = false;
    for (final layer in layers) {
      final signature = _signature(layer, session);
      final entry = _entries.putIfAbsent(layer.id, _ThumbnailEntry.new);
      if (entry.signature == signature) continue;
      entry.signature = signature;
      changed = true;
      if (!entry.loaded && entry.bytes == null) {
        _immediate.add(layer.id);
      } else {
        _pending.add(layer.id);
      }
    }
    if (!changed) return;
    _session = session;
    if (_immediate.isNotEmpty) {
      _scheduleImmediate(session);
    }
    if (_pending.isNotEmpty) {
      _timer?.cancel();
      _timer = Timer(debounce, _flushPending);
    }
  }

  /// Vide le cache (changement de session).
  void reset() {
    _timer?.cancel();
    _timer = null;
    _pending.clear();
    _immediate.clear();
    for (final entry in _entries.values) {
      entry.token++;
    }
    _entries.clear();
    _session = null;
  }

  /// Signature propre au calque : les données vectorielles/texte/style sont
  /// prises en compte finement. La révision globale de contenu n'est ajoutée
  /// que pour les calques dont les pixels peuvent changer sans que leur modèle
  /// Dart ne bouge (raster, groupe et calques masqués/à effets).
  int _signature(PixelityLayer layer, PixelitySession session) {
    final t = layer.transform;
    final pixelDependent =
        layer.kind == LayerKind.raster ||
        layer.kind == LayerKind.group ||
        layer.hasMask ||
        layer.effects.isNotEmpty;
    return Object.hash(
      layer.id,
      layer.kind.index,
      pixelDependent ? session.contentRevision : 0,
      layer.hasMask,
      layer.styles != null,
      effectsDigest(layer.effects),
      t.a,
      t.b,
      t.c,
      t.d,
      t.e,
      t.f,
      layer.opacity,
      layer.boundsX,
      layer.boundsY,
      layer.width,
      layer.height,
      layerStyleDigest(layer.styles),
      vectorDigest(layer.vector),
      textDigest(layer.text),
    );
  }

  void _scheduleImmediate(PixelitySession session) {
    if (_immediateScheduled) return;
    _immediateScheduled = true;
    scheduleMicrotask(() {
      _immediateScheduled = false;
      if (_disposed) return;
      final ids = _immediate.toList(growable: false);
      _immediate.clear();
      _startLoads(session, ids);
    });
  }

  void _flushPending() {
    _timer = null;
    if (_disposed) return;
    final session = _session;
    if (session == null) return;
    final ids = _pending.toList(growable: false);
    _pending.clear();
    _startLoads(session, ids);
  }

  void _startLoads(PixelitySession session, List<String> ids) {
    for (final id in ids) {
      final entry = _entries[id];
      if (entry == null) continue;
      final signature = entry.signature;
      if (signature == null || entry.loadingSignature == signature) continue;
      entry.loadingSignature = signature;
      entry.token++;
      final token = entry.token;
      unawaited(_load(session, id, signature, token));
    }
  }

  Future<void> _load(
    PixelitySession session,
    String id,
    int signature,
    int token,
  ) async {
    Uint8List? bytes;
    try {
      bytes = await session.layerThumbnail(id, size: size);
    } catch (_) {
      bytes = null;
    }
    if (_disposed) return;
    final entry = _entries[id];
    if (entry == null || entry.token != token || entry.signature != signature) {
      return;
    }
    entry.loadingSignature = null;
    entry.bytes = (bytes != null && bytes.isNotEmpty) ? bytes : null;
    entry.loaded = true;
    notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    _timer?.cancel();
    _timer = null;
    _session = null;
    super.dispose();
  }
}
