import 'package:material_ui/material_ui.dart';

/// Jetons de design de Pixelity.
///
/// Palette et typographie propres au projet : aucun mimétisme visuel avec
/// l'application de référence (voir docs/clean-room/PROTOCOL.md).
abstract final class Pal {
  static const bg = Color(0xFF0D0F14);
  static const surface = Color(0xFF15171F);
  static const surfaceAlt = Color(0xFF1C1F29);
  static const surfaceHigh = Color(0xFF242836);
  static const border = Color(0xFF2B3040);
  static const borderSoft = Color(0xFF21252F);

  static const text = Color(0xFFE8EAF2);
  static const textDim = Color(0xFF9BA2B5);
  // Contraste renforcé (≥ 4,5:1 sur surface et fond) pour les textes
  // secondaires, y compris en plein soleil / tablette.
  static const textFaint = Color(0xFF858CA1);

  // Panneaux flottants : base translucide, le flou vient de BackdropFilter.
  static const glass = Color(0xFF0F1117);
  static const glassBorder = Color(0x26FFFFFF);

  /// Teinte des pilules d'interface : fond du panneau Couleurs
  /// (`surfaceAlt`) conservé en transparence (~70 %), le flou restant porté
  /// par le `BackdropFilter` du groupe partagé.
  static const pillTint = Color(0xB31C1F29);

  /// Flou commun des pilules d'interface et des lignes de calques.
  static const double pillBlur = 22;

  static const accent = Color(0xFF7C5CFF);
  static const accentSoft = Color(0x2E7C5CFF);
  // Nuances bleues dédiées aux actions d'ajout (bouton « + » des calques).
  static const blue = Color(0xFF3B8CFF);
  static const blueSoft = Color(0xFF7CC4FF);
  static const good = Color(0xFF2DD4BF);
  static const warn = Color(0xFFFFB020);
  static const danger = Color(0xFFFF5A6E);

  static const canvasEdge = Color(0xFF07080B);

  /// Nuancier commun aux sélecteurs de couleur réutilisables.
  static const swatches = <Color>[
    Color(0xFF0D0F14),
    Color(0xFF3A3F4B),
    Color(0xFF8A8F9C),
    Color(0xFFF2E6D8),
    Color(0xFFE4572E),
    Color(0xFFF3A712),
    Color(0xFFF0C808),
    Color(0xFF7BD88F),
    Color(0xFF2DD4BF),
    Color(0xFF3F88C5),
    Color(0xFF7C5CFF),
    Color(0xFFD46BFF),
  ];
}

abstract final class UiFont {
  /// Police embarquée (Inter, licence OFL) : rendu identique sur Android et macOS.
  static const family = 'Inter';
}

abstract final class Radii {
  static const s = 8.0;
  static const m = 12.0;
  static const l = 18.0;
  static const pill = 999.0;
}

abstract final class Gaps {
  static const xs = 4.0;
  static const s = 8.0;
  static const m = 12.0;
  static const l = 16.0;
  static const xl = 24.0;
}

ThemeData buildTheme() {
  const scheme = ColorScheme.dark(
    primary: Pal.accent,
    onPrimary: Colors.white,
    primaryContainer: Pal.accentSoft,
    secondary: Pal.good,
    surface: Pal.surface,
    onSurface: Pal.text,
    surfaceContainerHighest: Pal.surfaceHigh,
    outline: Pal.border,
    error: Pal.danger,
  );

  final base = ThemeData(
    useMaterial3: true,
    brightness: Brightness.dark,
    colorScheme: scheme,
    scaffoldBackgroundColor: Pal.bg,
    splashFactory: InkSparkle.splashFactory,
    visualDensity: VisualDensity.compact,
    fontFamily: UiFont.family,
    // Retour visuel clavier explicite et contraste élevé sur les états
    // focus/survol, communs à tous les contrôles Material.
    focusColor: Pal.accent.withValues(alpha: 0.38),
    hoverColor: Colors.white.withValues(alpha: 0.08),
    highlightColor: Pal.accent.withValues(alpha: 0.18),
  );

  final tt = base.textTheme.apply(
    fontFamily: UiFont.family,
    bodyColor: Pal.text,
    displayColor: Pal.text,
  );

  return base.copyWith(
    textTheme: tt.copyWith(
      titleLarge: tt.titleLarge?.copyWith(
        fontSize: 20,
        fontWeight: FontWeight.w600,
        letterSpacing: -0.2,
      ),
      titleMedium: tt.titleMedium?.copyWith(
        fontSize: 15,
        fontWeight: FontWeight.w600,
      ),
      titleSmall: tt.titleSmall?.copyWith(
        fontSize: 13,
        fontWeight: FontWeight.w600,
      ),
      bodyMedium: tt.bodyMedium?.copyWith(fontSize: 13.5, height: 1.3),
      bodySmall: tt.bodySmall?.copyWith(
        fontSize: 12,
        color: Pal.textDim,
        height: 1.3,
      ),
      labelLarge: tt.labelLarge?.copyWith(
        fontSize: 13,
        fontWeight: FontWeight.w600,
      ),
      labelSmall: tt.labelSmall?.copyWith(
        fontSize: 10.5,
        fontWeight: FontWeight.w600,
        letterSpacing: 0.4,
      ),
    ),
    dividerTheme: const DividerThemeData(
      color: Pal.borderSoft,
      thickness: 1,
      space: 1,
    ),
    sliderTheme: const SliderThemeData(
      trackHeight: 3,
      activeTrackColor: Pal.accent,
      inactiveTrackColor: Pal.surfaceHigh,
      thumbColor: Colors.white,
      overlayColor: Pal.accentSoft,
      thumbShape: RoundSliderThumbShape(enabledThumbRadius: 6.5),
      overlayShape: RoundSliderOverlayShape(overlayRadius: 16),
      valueIndicatorShape: PaddleSliderValueIndicatorShape(),
      showValueIndicator: ShowValueIndicator.onDrag,
      valueIndicatorColor: Pal.surfaceHigh,
      valueIndicatorTextStyle: TextStyle(fontSize: 11, color: Pal.text),
    ),
    switchTheme: SwitchThemeData(
      thumbColor: WidgetStateProperty.resolveWith(
        (s) => s.contains(WidgetState.selected) ? Colors.white : Pal.textDim,
      ),
      trackColor: WidgetStateProperty.resolveWith(
        (s) => s.contains(WidgetState.selected) ? Pal.accent : Pal.surfaceHigh,
      ),
      trackOutlineColor: const WidgetStatePropertyAll(Colors.transparent),
    ),
    dialogTheme: const DialogThemeData(
      backgroundColor: Pal.surface,
      surfaceTintColor: Colors.transparent,
    ),
    bottomSheetTheme: const BottomSheetThemeData(
      backgroundColor: Pal.surface,
      surfaceTintColor: Colors.transparent,
      modalBackgroundColor: Pal.surface,
      showDragHandle: false,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.vertical(top: Radius.circular(Radii.l)),
      ),
    ),
    tooltipTheme: TooltipThemeData(
      decoration: BoxDecoration(
        color: Pal.surfaceHigh,
        borderRadius: BorderRadius.circular(Radii.s),
        border: Border.all(color: Pal.border),
      ),
      textStyle: const TextStyle(
        fontSize: 11.5,
        color: Pal.text,
        fontFamily: UiFont.family,
      ),
      waitDuration: const Duration(milliseconds: 450),
    ),
    snackBarTheme: const SnackBarThemeData(
      backgroundColor: Pal.surfaceHigh,
      contentTextStyle: TextStyle(color: Pal.text, fontFamily: UiFont.family),
      behavior: SnackBarBehavior.floating,
    ),
    textButtonTheme: TextButtonThemeData(
      style: TextButton.styleFrom(
        minimumSize: const Size(48, 48),
        padding: const EdgeInsets.symmetric(horizontal: Gaps.l),
        foregroundColor: Pal.accent,
      ),
    ),
    filledButtonTheme: FilledButtonThemeData(
      style: FilledButton.styleFrom(minimumSize: const Size(48, 48)),
    ),
    outlinedButtonTheme: OutlinedButtonThemeData(
      style: OutlinedButton.styleFrom(minimumSize: const Size(48, 48)),
    ),
  );
}
