# ui/ — application Flutter

Interface de l'application (Android d'abord, macOS ensuite). Créée en M1.

```
ui/
├── pubspec.yaml
├── lib/
│   ├── core/        # thème, tokens, navigation, DI, i18n, plateforme
│   ├── features/    # canvas, layers, tools, adjustments, color, export, settings
│   └── ui/          # composants réutilisables (sliders, chips, bottom sheets)
├── test/            # tests de widgets et goldens
└── android/         # projet Android (NDK, ABIs, manifeste)
```

Règles :

- Aucune logique métier, aucun calcul d'image : tout passe par `core/imagin-ffi`.
- L'état métier vit dans Rust, jamais dupliqué dans Dart.
- Les panneaux de réglage sont générés depuis les descripteurs exposés par le cœur.
- Pas de `CustomPainter` pour la composition raster : le canevas affiche des frames fournies par
  le moteur.

Commandes (à partir de M1) :

```bash
cd ui
flutter pub get
flutter run -d <device>
flutter analyze
flutter test
```
