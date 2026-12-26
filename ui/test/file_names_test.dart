import 'package:flutter_test/flutter_test.dart';
import 'package:pixelity/core/file_names.dart';

void main() {
  test('nom de projet déduit du nom de fichier sans transformation', () {
    expect(projectNameFromFileName('mon_projet.pixelity'), 'mon_projet');
    expect(projectNameFromFileName('Mon Projet Final.PIXELITY'), 'Mon Projet Final');
    expect(projectNameFromFileName('sans_extension'), 'sans_extension');
    expect(projectNameFromFileName('mon-projet.pixelity'), 'mon-projet');
    expect(projectNameFromFileName('archive.imgn'), 'archive');
    expect(projectNameFromFileName('/tmp/mon_projet.pixelity'), 'mon_projet');
    expect(projectNameFromFileName('mon_projet.psd'), 'mon_projet.psd');
  });

  test('nom de fichier proposé depuis le nom du projet', () {
    expect(fileNameForProject('Mon Projet'), 'Mon Projet.pixelity');
    expect(fileNameForProject('mon_projet_final'), 'mon_projet_final.pixelity');
    expect(fileNameForProject('Mon/Projet:final'), 'Mon_Projet_final.pixelity');
    expect(fileNameForProject('   '), 'document.pixelity');
  });
}
