import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/features/editor/canvas_controller.dart';

void main() {
  testWidgets('CanvasController déduplique fit et actions post-build', (
    tester,
  ) async {
    final controller = CanvasController();
    addTearDown(controller.dispose);

    var publishCount = 0;
    double? published;
    controller.publishFit(
      fit: 0.5,
      currentFit: 0,
      onPublish: (fit) {
        publishCount++;
        published = fit;
      },
    );
    controller.publishFit(
      fit: 0.5,
      currentFit: 0,
      onPublish: (fit) {
        publishCount++;
        published = fit;
      },
    );
    await tester.pump();
    expect(publishCount, 1);
    expect(published, 0.5);

    // Un fit déjà publié ne programme rien.
    controller.publishFit(
      fit: 0.5,
      currentFit: 0.5,
      onPublish: (_) => publishCount++,
    );
    await tester.pump();
    expect(publishCount, 1);

    var actions = 0;
    controller.schedulePostBuild(() => actions = 1);
    controller.schedulePostBuild(() => actions = 2);
    controller.flushPendingPostBuild();
    expect(actions, 2);
    await tester.pump();
    expect(actions, 2, reason: 'une seule action par frame, la dernière gagne');

    controller.schedulePostBuild(() => actions = 3);
    await tester.pump();
    expect(actions, 3);

    controller.dispose();
    controller.schedulePostBuild(() => actions = 4);
    await tester.pump();
    expect(actions, 3, reason: 'plus aucune action après dispose');
  });
}
