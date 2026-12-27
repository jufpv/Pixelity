import 'dart:io';

import 'package:flutter_test/flutter_test.dart';

/// Garde-fous structurels anti-régression : aucune mutation vectorielle
/// complète (`updateVectorLayer`) ne doit subsister dans le contrat ou l'UI,
/// et l'édition de nœuds doit passer par les commandes sémantiques coalescées.
void main() {
  String read(String path) => File(path).readAsStringSync();

  group('consolidation vectorielle — garde-fous source', () {
    test(
      'le contrat et les implémentations exposent des commandes sémantiques',
      () {
        final contract = read('lib/domain/session.dart');
        expect(contract, isNot(contains('updateVectorLayer')));
        for (final method in [
          'setVectorFill',
          'setVectorStroke',
          'appendShapeToVectorLayer',
          'beginNodeEdit',
          'updateNodeDrag',
          'endNodeEdit',
          'cancelNodeEdit',
          'deleteNode',
          'insertNode',
          'setNodeSmooth',
          'setNodePosition',
          'roundNodeCorner',
        ]) {
          expect(contract, contains('void $method('), reason: method);
        }

        final ffi = read('lib/data/ffi_session.dart');
        expect(ffi, isNot(contains('updateVectorLayer')));
        expect(ffi, contains('_PendingNodeDrag'));
        expect(ffi, contains('_pendingNodeDrag'));
        expect(ffi, contains('_handle.updateNodeDrag('));
        expect(ffi, contains('_handle.beginNodeEdit('));
        expect(ffi, contains('_handle.endNodeEdit('));
        expect(ffi, contains('_handle.cancelNodeEdit'));
        expect(ffi, contains('_handle.setNodePosition('));
        expect(ffi, contains('_handle.roundNodeCorner('));
        expect(ffi, contains('_liveSignal.emit()'));

        final mock = read('test/support/mock_session.dart');
        expect(mock, isNot(contains('void updateVectorLayer')));
        expect(mock, contains('void beginNodeEdit('));
        expect(mock, contains('void updateNodeDrag('));
        expect(mock, contains('void endNodeEdit('));
        expect(mock, contains('void appendShapeToVectorLayer('));
      },
    );

    test(
      'le canevas ne recopie plus VectorData et ne remplace plus le calque',
      () {
        final canvas = read('lib/features/editor/canvas_view.dart');
        expect(canvas, isNot(contains('_nodesDraft')));
        expect(canvas, isNot(contains('updateVectorLayer')));
        expect(canvas, isNot(contains('session.appendShapeToVectorLayer(')));
        expect(canvas, contains('session.beginNodeEdit('));
        expect(canvas, contains('session.updateNodeDrag('));
        expect(canvas, contains('session.endNodeEdit('));
        expect(canvas, contains('session.cancelNodeEdit('));
        expect(canvas, contains('_NodeDragOverride'));

        final tools = read('lib/features/editor/vector_tools.dart');
        expect(tools, isNot(contains('updateVectorLayer')));
        expect(tools, contains('session.deleteNode('));
        expect(tools, contains('session.insertNode('));
        expect(tools, contains('session.setNodePosition('));
        expect(
          read('lib/features/editor/bottom_nodes_controls.dart'),
          contains('node-position-x'),
        );
      },
    );
  });
}
