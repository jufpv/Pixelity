import 'dart:async';
import 'dart:typed_data';

import 'package:material_ui/material_ui.dart';

import '../../../domain/models.dart';
import '../../../domain/session.dart';

class _ThumbnailEntry {
  String signature = '';
  Uint8List? bytes;
  bool loaded = false;
  int token = 0;
  String? loadingSignature;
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

  String _signature(PixelityLayer layer, PixelitySession session) {
    final t = layer.transform;
    return [
      layer.id,
      layer.kind.index,
      session.contentRevision,
      layer.hasMask ? 1 : 0,
      layer.styles != null ? 1 : 0,
      layer.effects
          .map((fx) => '${fx.id}:${fx.effectId}:${fx.enabled ? 1 : 0}')
          .join(','),
      t.a.toStringAsFixed(4),
      t.b.toStringAsFixed(4),
      t.c.toStringAsFixed(4),
      t.d.toStringAsFixed(4),
      t.e.toStringAsFixed(4),
      t.f.toStringAsFixed(4),
      layer.opacity.toStringAsFixed(3),
      layer.width,
      layer.height,
      layer.subtitle ?? '',
    ].join('|');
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
      if (entry.loadingSignature == signature) continue;
      entry.loadingSignature = signature;
      entry.token++;
      final token = entry.token;
      unawaited(_load(session, id, signature, token));
    }
  }

  Future<void> _load(
    PixelitySession session,
    String id,
    String signature,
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
