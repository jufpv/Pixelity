import 'dart:ui' show Offset, Size, VoidCallback;

import 'package:flutter/scheduler.dart' show SchedulerBinding, SchedulerPhase;
import 'package:flutter/widgets.dart' show WidgetsBinding;

import '../../domain/session.dart';

/// Géométrie d'une fenêtre de document demandée au cœur Rust.
class CanvasViewportGeometry {
  const CanvasViewportGeometry({
    required this.docId,
    required this.x,
    required this.y,
    required this.width,
    required this.height,
    required this.outWidth,
    required this.outHeight,
  });

  final String docId;
  final double x;
  final double y;
  final double width;
  final double height;
  final int outWidth;
  final int outHeight;

  String keyWith(int revision) =>
      '$docId|${x.toStringAsFixed(3)}|${y.toStringAsFixed(3)}|'
      '${width.toStringAsFixed(3)}|${height.toStringAsFixed(3)}|'
      '${outWidth}x$outHeight@$revision';

  CanvasViewportRequest toRequest() => CanvasViewportRequest(
    x: x,
    y: y,
    width: width,
    height: height,
    outWidth: outWidth,
    outHeight: outHeight,
  );
}

/// État de vue non-widget du canevas et planificateur des effets de bord.
///
/// `build` se contente de décrire la vue courante ; l'attache de la surface
/// directe, la demande de frame et la publication du fit sont différées hors
/// de la phase de construction par ce contrôleur, ce qui évite les mutations
/// et les callbacks synthétiques pendant `build`.
class CanvasController {
  Offset displayOrigin = Offset.zero;
  double displayScale = 1;
  Size viewportSize = Size.zero;
  CanvasViewportGeometry? currentGeometry;

  double? _scheduledFit;
  VoidCallback? _pendingPostBuild;
  bool _postBuildScheduled = false;
  bool _disposed = false;

  /// Publie le facteur de fit après la frame courante, une seule fois par
  /// valeur, sans empiler de callbacks à chaque tick de pincement.
  void publishFit({
    required double fit,
    required double currentFit,
    required void Function(double fit) onPublish,
  }) {
    if (_disposed) return;
    if (currentFit > 0 && (currentFit - fit).abs() < 0.000001) {
      _scheduledFit = null;
      return;
    }
    if (_scheduledFit != null && (_scheduledFit! - fit).abs() < 0.000001) {
      return;
    }
    _scheduledFit = fit;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (_disposed) return;
      _scheduledFit = null;
      onPublish(fit);
    });
    final scheduler = SchedulerBinding.instance;
    if (!scheduler.hasScheduledFrame &&
        (scheduler.schedulerPhase == SchedulerPhase.idle ||
            scheduler.schedulerPhase == SchedulerPhase.postFrameCallbacks)) {
      scheduler.scheduleFrame();
    }
  }

  /// Remplace l'action différée à exécuter après la frame en cours (une seule
  /// par frame, la dernière gagne).
  void schedulePostBuild(VoidCallback action) {
    if (_disposed) return;
    _pendingPostBuild = action;
    if (_postBuildScheduled) return;
    _postBuildScheduled = true;
    final scheduler = SchedulerBinding.instance;
    scheduler.addPostFrameCallback((_) {
      _postBuildScheduled = false;
      flushPendingPostBuild();
    });
    if (!scheduler.hasScheduledFrame &&
        (scheduler.schedulerPhase == SchedulerPhase.idle ||
            scheduler.schedulerPhase == SchedulerPhase.postFrameCallbacks)) {
      scheduler.scheduleFrame();
    }
  }

  /// Exécute immédiatement l'action différée en attente (par exemple avant
  /// d'envoyer une frame, pour que la géométrie de travail du drag courant
  /// remplace celle de la frame précédente).
  void flushPendingPostBuild() {
    if (_disposed) return;
    final next = _pendingPostBuild;
    _pendingPostBuild = null;
    next?.call();
  }

  /// Annule les callbacks différés (démontage du canevas).
  void dispose() {
    if (_disposed) return;
    _disposed = true;
    _pendingPostBuild = null;
    _scheduledFit = null;
  }
}
