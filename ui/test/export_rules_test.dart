import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/data/mock_session.dart';
import 'package:pixelity/domain/export_rules.dart';
import 'package:pixelity/domain/models.dart';
import 'package:pixelity/domain/session.dart';

void main() {
  test('MockSession produit un export SVG vectoriel', () async {
    final session = MockSession();
    addTearDown(session.dispose);
    session.createDocument(
      const NewDocumentSpec(name: 'Affiche', width: 200, height: 100),
    );
    session.addVectorLayer(
      const VectorData(
        path: VectorPathData([
          SubpathData(
            nodes: [
              PathNodeData(point: VectorPointData(10, 10)),
              PathNodeData(point: VectorPointData(60, 10)),
              PathNodeData(point: VectorPointData(60, 60)),
            ],
            closed: true,
          ),
        ]),
        fill: FillData.solid(0xFFFF0000),
      ),
    );
    final artifact = await session.exportDocumentFile(
      ExportSettings(format: 'svg', scale: 2),
    );
    expect(artifact, isNotNull);
    expect(artifact!.fileName, 'Affiche.svg');
    expect(artifact.mimeType, 'image/svg+xml');
    expect(artifact.width, 400);
    expect(artifact.height, 200);
    final svg = utf8.decode(artifact.bytes);
    expect(svg, contains('<svg '));
    expect(svg, contains('viewBox="0 0 200 100"'));
    expect(svg, contains('<path '));
    expect(svg, contains('#ff0000'));
  });

  group('exportFormatIsLossy', () {
    test('reconnaît les formats avec perte', () {
      expect(exportFormatIsLossy('jpeg'), isTrue);
      expect(exportFormatIsLossy('webp'), isTrue);
      expect(exportFormatIsLossy('heic'), isTrue);
    });

    test('rejette les formats sans perte et inconnus', () {
      expect(exportFormatIsLossy('png'), isFalse);
      expect(exportFormatIsLossy('tiff'), isFalse);
      expect(exportFormatIsLossy('psd'), isFalse);
      expect(exportFormatIsLossy('pdf'), isFalse);
      expect(exportFormatIsLossy('svg'), isFalse);
      expect(exportFormatIsLossy(''), isFalse);
    });

    test('tolère la casse et les espaces', () {
      expect(exportFormatIsLossy(' JPEG '), isTrue);
      expect(exportFormatIsLossy('WebP'), isTrue);
      expect(exportFormatIsLossy('Heic'), isTrue);
      expect(exportFormatIsLossy(' PNG '), isFalse);
    });
  });

  group('exportFormatSupportsAlpha', () {
    test('reconnaît les formats avec transparence', () {
      expect(exportFormatSupportsAlpha('png'), isTrue);
      expect(exportFormatSupportsAlpha('webp'), isTrue);
      expect(exportFormatSupportsAlpha('tiff'), isTrue);
      expect(exportFormatSupportsAlpha('svg'), isTrue);
    });

    test('rejette les formats sans transparence et inconnus', () {
      expect(exportFormatSupportsAlpha('jpeg'), isFalse);
      expect(exportFormatSupportsAlpha('heic'), isFalse);
      expect(exportFormatSupportsAlpha('psd'), isFalse);
      expect(exportFormatSupportsAlpha('pdf'), isFalse);
      expect(exportFormatSupportsAlpha(''), isFalse);
    });

    test('tolère la casse et les espaces', () {
      expect(exportFormatSupportsAlpha(' PNG '), isTrue);
      expect(exportFormatSupportsAlpha('WebP'), isTrue);
      expect(exportFormatSupportsAlpha('TIFF'), isTrue);
      expect(exportFormatSupportsAlpha(' JPEG '), isFalse);
    });
  });

  group('estimateExportBytes', () {
    test('applique la formule exacte par format', () {
      const pixels = 1000000;
      expect(
        estimateExportBytes(format: 'png', pixels: pixels, quality: 0.9),
        (pixels * 0.95).round(),
      );
      expect(
        estimateExportBytes(format: 'jpeg', pixels: pixels, quality: 0.9),
        (pixels * 0.22 * (0.4 + 0.9)).round(),
      );
      expect(
        estimateExportBytes(format: 'webp', pixels: pixels, quality: 0.5),
        (pixels * 0.16 * (0.4 + 0.5)).round(),
      );
      expect(
        estimateExportBytes(format: 'tiff', pixels: pixels, quality: 0.9),
        (pixels * 3.0).round(),
      );
      expect(
        estimateExportBytes(format: 'psd', pixels: pixels, quality: 0.9),
        (pixels * 0.7).round(),
      );
      expect(
        estimateExportBytes(format: 'svg', pixels: pixels, quality: 0.9),
        (pixels * 0.35).round(),
      );
      expect(
        estimateExportBytes(format: 'pdf', pixels: pixels, quality: 0.9),
        (pixels * 0.5).round(),
      );
    });

    test('la qualité influence jpeg et webp uniquement', () {
      const pixels = 500000;
      final jpegLow = estimateExportBytes(
        format: 'jpeg',
        pixels: pixels,
        quality: 0.1,
      );
      final jpegHigh = estimateExportBytes(
        format: 'jpeg',
        pixels: pixels,
        quality: 1,
      );
      expect(jpegHigh, greaterThan(jpegLow));

      final webpLow = estimateExportBytes(
        format: 'webp',
        pixels: pixels,
        quality: 0.1,
      );
      final webpHigh = estimateExportBytes(
        format: 'webp',
        pixels: pixels,
        quality: 1,
      );
      expect(webpHigh, greaterThan(webpLow));

      expect(
        estimateExportBytes(format: 'png', pixels: pixels, quality: 0.1),
        estimateExportBytes(format: 'png', pixels: pixels, quality: 1),
      );
    });

    test(
      'zéro pixel donne zéro octet et format inconnu vaut 0.5 par pixel',
      () {
        expect(estimateExportBytes(format: 'png', pixels: 0, quality: 0.9), 0);
        expect(
          estimateExportBytes(format: 'inconnu', pixels: 1000, quality: 0.9),
          500,
        );
      },
    );
  });

  group('exportScaleForWidthPreset', () {
    test('largeur nulle correspond à l\'original (1.0)', () {
      expect(
        exportScaleForWidthPreset(presetWidth: 0, documentWidth: 4032),
        1.0,
      );
      expect(
        exportScaleForWidthPreset(presetWidth: 0, documentWidth: null),
        1.0,
      );
    });

    test('calcule le rapport largeur cible / largeur document', () {
      expect(
        exportScaleForWidthPreset(presetWidth: 1920, documentWidth: 3840),
        0.5,
      );
      expect(
        exportScaleForWidthPreset(presetWidth: 3840, documentWidth: 1920),
        2.0,
      );
      expect(
        exportScaleForWidthPreset(presetWidth: 640, documentWidth: 4032),
        640 / 4032,
      );
    });

    test('utilise la largeur du préréglage si le document est absent', () {
      expect(
        exportScaleForWidthPreset(presetWidth: 1920, documentWidth: null),
        1.0,
      );
    });

    test('borne le résultat entre 0.05 et 2', () {
      expect(
        exportScaleForWidthPreset(presetWidth: 640, documentWidth: 100000),
        0.05,
      );
      expect(
        exportScaleForWidthPreset(presetWidth: 3840, documentWidth: 100),
        2.0,
      );
    });
  });
}
