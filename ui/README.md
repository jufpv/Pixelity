# ui/ — application Flutter

Interface de l'application (Android d'abord, macOS ensuite). **M1 : interface complète**,
alimentée par une session locale (`MockSession`) ; le branchement du cœur Rust se fera
en M2 sans réécrire les écrans.

## État

- Écran Documents : récents, nouveau document, modèles (V2), accès aux préférences.
- Éditeur : canevas plein cadre zoomable, repères, grille, poignées de transformation,
  en-tête bord à bord (barre d'état + document), panneau flottant unique à droite (outils, calques, réglages…),
  lanceurs de panneaux dans la sidebar d'outils (pas de dock),
  barre d'outils complète (30 outils), barre contextuelle générée par descripteurs.
- Panneaux : calques (modes de fusion, masques, groupes), réglages (18 réglages, 4 catégories),
  effets (31 effets, 9 catégories), couleur (roue, harmonies, nuancier), historique,
  bibliothèque (pinceaux, formes).
- Export : 8 formats, qualité, échelle, profil, métadonnées, transparence.
- Préférences : général, édition, canevas, espace de travail, stockage, à propos.

## Structure

```
lib/
  main.dart                point d'entrée
  app.dart                 MaterialApp, thème, comportement de défilement
  core/
    theme.dart             jetons de design (palette, rayons, thème)
    widgets.dart           composants partagés (panneaux, sliders, chips…)
  domain/
    models.dart            document, calques, outils, presets
    controls.dart          descripteurs de contrôles
    catalog.dart           catalogue (outils, réglages, effets, pinceaux, formes)
    session.dart           contrat ImaginSession (miroir du futur pont FFI)
  data/
    mock_session.dart      implémentation locale provisoire
  features/
    documents/             écran d'accueil, nouveau document
    editor/                écran d'édition, canevas, barre contextuelle, panneaux flottants
      panels/              calques, réglages, effets, couleur, historique, bibliothèque
    settings/              préférences
```

## Règles

- Aucun calcul d'image dans Dart : le canevas affichera des frames fournies par Rust.
- Pas de logique métier dans les widgets : tout passe par `ImaginSession`.
- Les panneaux sont générés depuis les descripteurs ; ajouter un réglage = ajouter un descripteur.
- Thème et iconographie originaux (clean-room), aucun asset de l'application de référence.

## Commandes

```bash
cd ui
flutter pub get
flutter analyze
flutter test
flutter run -d macos      # ou -d chrome en attendant l'Android SDK
```

Le projet Android est généré (`android/`), mais le SDK Android n'est pas installé sur cette
machine : la CI Android sera branchée en M1 lors de la mise en place du runner.
