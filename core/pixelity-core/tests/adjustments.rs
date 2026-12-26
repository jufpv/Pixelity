use pixelity_core::adjustments::{
    curve_eval, descriptor, AdjustmentOp, ControlKind, CurveInterpolation, DESCRIPTORS,
};
use pixelity_core::color::{linear_to_srgb, srgb_to_linear};
use pixelity_core::{AdjustmentInfo, ControlStore, LinRgba, Rgba8};

fn info(id: &str) -> AdjustmentInfo {
    let descriptor = descriptor(id).expect("descripteur");
    AdjustmentInfo::new(id, descriptor.name, descriptor.category, descriptor.summary)
}

fn resolve(id: &str, store: &ControlStore) -> AdjustmentOp {
    AdjustmentOp::resolve(&info(id), "adj:test", store)
}

fn neutral_uniform() -> [LinRgba; 5] {
    [
        LinRgba::TRANSPARENT,
        LinRgba::BLACK,
        LinRgba::WHITE,
        LinRgba::from_straight(0.2, 0.4, 0.6, 1.0),
        LinRgba::from_straight(0.9, 0.1, 0.3, 0.5),
    ]
}

fn buffer_of_three() -> Vec<LinRgba> {
    vec![
        LinRgba::TRANSPARENT,
        LinRgba::from_straight(0.2, 0.4, 0.6, 1.0),
        LinRgba::from_straight(0.8, 0.3, 0.1, 0.4),
    ]
}

fn assert_bounded(buffer: &[LinRgba]) {
    for pixel in buffer {
        assert!(pixel.r.is_finite() && pixel.g.is_finite() && pixel.b.is_finite());
        assert!(pixel.a.is_finite());
        assert!(pixel.r >= 0.0 && pixel.r <= pixel.a + 1e-6);
        assert!(pixel.g >= 0.0 && pixel.g <= pixel.a + 1e-6);
        assert!(pixel.b >= 0.0 && pixel.b <= pixel.a + 1e-6);
    }
}

#[test]
fn descripteurs_et_defauts_du_catalogue() {
    assert_eq!(DESCRIPTORS.len(), 20);
    let sharpen = descriptor("sharpen").unwrap();
    let amount = sharpen.controls.iter().find(|c| c.id == "amount").unwrap();
    assert_eq!(amount.kind, ControlKind::Slider);
    assert!((amount.default_number - 0.4).abs() < 1e-12);
    let radius = sharpen.controls.iter().find(|c| c.id == "radius").unwrap();
    assert!((radius.default_number - 1.2).abs() < 1e-12);
    let threshold = sharpen
        .controls
        .iter()
        .find(|c| c.id == "threshold")
        .unwrap();
    assert!((threshold.default_number - 0.05).abs() < 1e-12);
    assert_eq!(
        descriptor("curves")
            .unwrap()
            .controls
            .iter()
            .filter(|c| c.id == "strength")
            .count(),
        1
    );
}

#[test]
fn defauts_neutres_et_non_neutres() {
    let store = ControlStore::new();
    for id in [
        "exposure",
        "whiteBalance",
        "levels",
        "curves",
        "clarity",
        "hsl",
        "vibrance",
        "colorBalance",
        "channelMixer",
        "colorReplace",
        "lut",
        "colorMatch",
    ] {
        let op = resolve(id, &store);
        assert!(op.is_neutral(), "{id} devrait être neutre par défaut");
        let mut buffer = buffer_of_three();
        let before = buffer.clone();
        op.apply_buffer(&mut buffer, 3, 1);
        assert_eq!(buffer, before, "{id} ne doit pas toucher le tampon");
    }
    for id in [
        "sharpen",
        "denoise",
        "deband",
        "monochrome",
        "invert",
        "posterize",
        "threshold",
        "superResolution",
    ] {
        let op = resolve(id, &store);
        assert!(!op.is_neutral(), "{id} devrait agir par défaut");
    }
    // Le moteur serveur de super-résolution est refusé en M8 : identité.
    let mut server_store = ControlStore::new();
    server_store.set_choice("adj:test", "engine", "Serveur");
    let server = resolve("superResolution", &server_store);
    assert!(server.is_neutral());
    let mut buffer = buffer_of_three();
    let before = buffer.clone();
    server.apply_buffer(&mut buffer, 3, 1);
    assert_eq!(buffer, before);
}

#[test]
fn identite_exacte_des_cas_neutres_sur_pixels_divers() {
    let store = ControlStore::new();
    for id in ["exposure", "levels", "curves", "clarity", "hsl", "lut"] {
        let op = resolve(id, &store);
        for pixel in neutral_uniform() {
            assert_eq!(op.apply_pixel(pixel), pixel, "{id}");
            let mut buffer = [pixel];
            op.apply_buffer(&mut buffer, 1, 1);
            assert_eq!(buffer[0], pixel, "{id}");
        }
    }
}

#[test]
fn resolve_et_champs_partial_eq() {
    let mut store = ControlStore::new();
    store.set_number("adj:test", "exposure", 1.5);
    let a = resolve("exposure", &store);
    let b = resolve("exposure", &store);
    assert_eq!(a, b);
    assert_eq!(a.clone(), a);
    let mut other = ControlStore::new();
    other.set_number("adj:test", "exposure", 0.5);
    let c = resolve("exposure", &other);
    assert_ne!(a, c);
    // Les défauts de netteté sont bien ceux du catalogue.
    let defaults = resolve("sharpen", &ControlStore::new());
    let mut explicit = ControlStore::new();
    explicit.set_number("adj:test", "amount", 0.4);
    explicit.set_number("adj:test", "radius", 1.2);
    explicit.set_number("adj:test", "threshold", 0.05);
    explicit.set_number("adj:test", "halo", 1.0);
    assert_eq!(defaults, resolve("sharpen", &explicit));
    assert_eq!(resolve("exposure", &store).id, "exposure");
    let unknown = AdjustmentOp::resolve(
        &AdjustmentInfo::new("inconnu", "Inconnu", "Test", ""),
        "adj:test",
        &store,
    );
    assert!(unknown.is_neutral());
    assert_eq!(
        unknown.apply_pixel(LinRgba::from_straight(0.1, 0.2, 0.3, 1.0)),
        LinRgba::from_straight(0.1, 0.2, 0.3, 1.0)
    );
}

#[test]
fn operateur_envoyable_et_synchronisable() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<AdjustmentOp>();
}

#[test]
fn exposition_double_le_lineaire_et_neutre_si_zero() {
    let mut store = ControlStore::new();
    store.set_number("adj:test", "exposure", 1.0);
    let op = resolve("exposure", &store);
    assert!(!op.is_neutral());
    let out = op.apply_pixel(LinRgba::from_straight(0.2, 0.2, 0.2, 1.0));
    assert!((out.r - 0.4).abs() < 1e-5, "{}", out.r);
    assert!((out.g - 0.4).abs() < 1e-5);
    assert!((out.b - 0.4).abs() < 1e-5);
    // -1 EV divise par deux.
    store.set_number("adj:test", "exposure", -1.0);
    let down = resolve("exposure", &store).apply_pixel(LinRgba::from_straight(0.4, 0.4, 0.4, 1.0));
    assert!((down.r - 0.2).abs() < 1e-5);
}

#[test]
fn exposition_contraste_point_noir_et_recuperation() {
    let mut store = ControlStore::new();
    store.set_number("adj:test", "contrast", 1.0);
    let contrast = resolve("exposure", &store);
    let dark = contrast.apply_pixel(LinRgba::from_straight(
        srgb_to_linear(0.4),
        srgb_to_linear(0.4),
        srgb_to_linear(0.4),
        1.0,
    ));
    assert!(linear_to_srgb(dark.r) < 0.35);
    let bright = contrast.apply_pixel(LinRgba::from_straight(
        srgb_to_linear(0.7),
        srgb_to_linear(0.7),
        srgb_to_linear(0.7),
        1.0,
    ));
    assert!(linear_to_srgb(bright.r) > 0.75);

    let mut store = ControlStore::new();
    store.set_number("adj:test", "blackPoint", 0.2);
    let black = resolve("exposure", &store).apply_pixel(LinRgba::from_straight(0.1, 0.1, 0.1, 1.0));
    assert_eq!(black.r, 0.0);

    let mut store = ControlStore::new();
    store.set_number("adj:test", "recovery", 1.0);
    let recovered =
        resolve("exposure", &store).apply_pixel(LinRgba::from_straight(0.95, 0.95, 0.95, 1.0));
    assert!(recovered.r < 0.95 && recovered.r > 0.0);
}

#[test]
fn balance_des_blancs_chaud_froid_et_teinte() {
    let mut store = ControlStore::new();
    store.set_number("adj:test", "temperature", 11000.0);
    let warm =
        resolve("whiteBalance", &store).apply_pixel(LinRgba::from_straight(0.5, 0.5, 0.5, 1.0));
    assert!(warm.r > warm.g && warm.g > warm.b);
    store.set_number("adj:test", "temperature", 2000.0);
    let cool =
        resolve("whiteBalance", &store).apply_pixel(LinRgba::from_straight(0.5, 0.5, 0.5, 1.0));
    assert!(cool.b > cool.g && cool.g > cool.r);
    store.set_number("adj:test", "temperature", 6500.0);
    store.set_number("adj:test", "tint", 100.0);
    let magenta =
        resolve("whiteBalance", &store).apply_pixel(LinRgba::from_straight(0.5, 0.5, 0.5, 1.0));
    assert!(magenta.g < magenta.r && magenta.g < magenta.b);
    // Les actions ne participent pas à la résolution.
    store.set_number("adj:test", "grayPoint", 0.8);
    store.set_number("adj:test", "auto", 1.0);
    store.set_number("adj:test", "tint", 0.0);
    assert!(resolve("whiteBalance", &store).is_neutral());
}

#[test]
fn niveaux_mapping_borne_et_par_canal() {
    let mut store = ControlStore::new();
    store.set_number("adj:test", "inBlack", 0.2);
    store.set_number("adj:test", "inWhite", 0.8);
    let op = resolve("levels", &store);
    let low = op.apply_pixel(LinRgba::from_straight(0.2, 0.2, 0.2, 1.0));
    assert_eq!(low.r, 0.0);
    let high = op.apply_pixel(LinRgba::from_straight(0.8, 0.8, 0.8, 1.0));
    assert!((high.r - 1.0).abs() < 1e-6);
    let clipped = op.apply_pixel(LinRgba::from_straight(0.0, 1.0, 0.5, 1.0));
    assert!(clipped.r == 0.0 && clipped.g == 1.0);
    // Canal rouge seulement.
    let mut store = ControlStore::new();
    store.set_choice("adj:test", "channel", "Rouge");
    store.set_number("adj:test", "outBlack", 0.2);
    let red_only =
        resolve("levels", &store).apply_pixel(LinRgba::from_straight(0.2, 0.2, 0.2, 1.0));
    assert!((red_only.r - 0.36).abs() < 1e-6);
    assert!((red_only.g - 0.2).abs() < 1e-6);
    assert!((red_only.b - 0.2).abs() < 1e-6);
    // Gamma > 1 éclaircit les tons moyens.
    let mut store = ControlStore::new();
    store.set_number("adj:test", "gamma", 2.0);
    let gamma =
        resolve("levels", &store).apply_pixel(LinRgba::from_straight(0.25, 0.25, 0.25, 1.0));
    assert!((gamma.r - 0.5).abs() < 1e-4);
}

#[test]
fn courbes_eval_et_courbe_en_s() {
    let points = [(0.0, 0.0), (0.5, 0.25), (1.0, 1.0)];
    assert!((curve_eval(&points, CurveInterpolation::Linear, 0.25) - 0.125).abs() < 1e-6);
    for interpolation in [
        CurveInterpolation::Monotone,
        CurveInterpolation::CatmullRom,
        CurveInterpolation::Linear,
    ] {
        let mut previous = -1.0;
        for step in 0..=100 {
            let value = curve_eval(&points, interpolation, step as f32 / 100.0);
            assert!((0.0..=1.0).contains(&value));
            assert!(value + 1e-5 >= previous, "non monotone");
            previous = value;
        }
    }
    assert_eq!(curve_eval(&points, CurveInterpolation::Monotone, -1.0), 0.0);
    assert_eq!(curve_eval(&points, CurveInterpolation::Monotone, 2.0), 1.0);
    assert!((curve_eval(&[], CurveInterpolation::Linear, 0.3) - 0.3).abs() < 1e-6);

    // Défauts : identité exacte.
    let identity = resolve("curves", &ControlStore::new());
    let pixel = LinRgba::from_straight(srgb_to_linear(0.3), 0.2, 0.7, 1.0);
    assert_eq!(identity.apply_pixel(pixel), pixel);

    // Courbe en S : sombre les basses lumières et éclaircit les hautes.
    let mut store = ControlStore::new();
    store.set_number("adj:test", "strength", 1.0);
    let s_curve = resolve("curves", &store);
    let dark = s_curve.apply_pixel(LinRgba::from_straight(
        srgb_to_linear(0.25),
        srgb_to_linear(0.25),
        srgb_to_linear(0.25),
        1.0,
    ));
    let bright = s_curve.apply_pixel(LinRgba::from_straight(
        srgb_to_linear(0.75),
        srgb_to_linear(0.75),
        srgb_to_linear(0.75),
        1.0,
    ));
    assert!(linear_to_srgb(dark.r) < 0.24);
    assert!(linear_to_srgb(bright.r) > 0.76);
    let mid = s_curve.apply_pixel(LinRgba::from_straight(
        srgb_to_linear(0.5),
        srgb_to_linear(0.5),
        srgb_to_linear(0.5),
        1.0,
    ));
    assert!((linear_to_srgb(mid.r) - 0.5).abs() < 1e-3);

    // Strenght négatif inverse la courbe.
    store.set_number("adj:test", "strength", -1.0);
    let inverse = resolve("curves", &store);
    let dark_inv = inverse.apply_pixel(LinRgba::from_straight(
        srgb_to_linear(0.25),
        srgb_to_linear(0.25),
        srgb_to_linear(0.25),
        1.0,
    ));
    assert!(linear_to_srgb(dark_inv.r) > 0.26);
}

#[test]
fn teinte_saturation_luminance() {
    let mut store = ControlStore::new();
    store.set_choice("adj:test", "band", "Rouge");
    store.set_number("adj:test", "hue", 120.0);
    let shifted = resolve("hsl", &store).apply_pixel(LinRgba::from_straight(1.0, 0.0, 0.0, 1.0));
    assert!(
        shifted.g > 0.1,
        "la teinte rouge doit tourner vers le vert/jaune"
    );
    // Désaturation complète de la bande rouge.
    let mut store = ControlStore::new();
    store.set_choice("adj:test", "band", "Rouge");
    store.set_number("adj:test", "saturation", -1.0);
    let gray = resolve("hsl", &store).apply_pixel(LinRgba::from_straight(1.0, 0.0, 0.0, 1.0));
    assert!((gray.r - gray.g).abs() < 1e-4 && (gray.g - gray.b).abs() < 1e-4);
    // Une bande non concernée n'est pas modifiée.
    let mut store = ControlStore::new();
    store.set_choice("adj:test", "band", "Bleu");
    store.set_number("adj:test", "saturation", -1.0);
    let untouched = resolve("hsl", &store).apply_pixel(LinRgba::from_straight(1.0, 0.0, 0.0, 1.0));
    assert!((untouched.r - 1.0).abs() < 1e-4);
}

#[test]
fn vibrance_et_protection_des_peaux() {
    let mut store = ControlStore::new();
    store.set_number("adj:test", "vibrance", 1.0);
    store.set_number("adj:test", "skinProtect", 0.0);
    let op = resolve("vibrance", &store);
    let muted = LinRgba::from_straight(
        srgb_to_linear(0.55),
        srgb_to_linear(0.5),
        srgb_to_linear(0.42),
        1.0,
    );
    let out = op.apply_pixel(muted);
    let before_spread = srgb_to_linear(0.55) - srgb_to_linear(0.42);
    let after_spread = out.r - out.b;
    assert!(after_spread > before_spread);

    // La peau est protégée : l'effet y est plus faible.
    let skin_a = LinRgba::from_straight(
        srgb_to_linear(0.8),
        srgb_to_linear(0.55),
        srgb_to_linear(0.4),
        1.0,
    );
    let without = op.apply_pixel(skin_a);
    store.set_number("adj:test", "skinProtect", 1.0);
    let protected = resolve("vibrance", &store).apply_pixel(skin_a);
    let diff_without = (without.r - skin_a.r).abs();
    let diff_protected = (protected.r - skin_a.r).abs();
    assert!(diff_protected < diff_without + 1e-6);
}

#[test]
fn etalonnage_et_melangeur_de_canaux() {
    let mut store = ControlStore::new();
    store.set_number("adj:test", "amount", 1.0);
    store.set_choice("adj:test", "range", "Hautes lumières");
    store.set_number("adj:test", "hue", 0.0);
    let balanced =
        resolve("colorBalance", &store).apply_pixel(LinRgba::from_straight(0.8, 0.8, 0.8, 1.0));
    assert!(balanced.r > balanced.g && balanced.r > balanced.b);
    assert!((balanced.g - balanced.b).abs() < 1e-4);
    // amount = 0 reste neutre quel que soit le reste.
    let mut store = ControlStore::new();
    store.set_number("adj:test", "hue", 40.0);
    assert!(resolve("colorBalance", &store).is_neutral());

    // Mélangeur : défaut identité, puis Vert = ancien Bleu.
    let neutral = resolve("channelMixer", &ControlStore::new());
    let pixel = LinRgba::from_straight(0.2, 0.4, 0.6, 1.0);
    assert_eq!(neutral.apply_pixel(pixel), pixel);
    let mut store = ControlStore::new();
    store.set_choice("adj:test", "output", "Vert");
    store.set_number("adj:test", "red", 0.0);
    store.set_number("adj:test", "green", 0.0);
    store.set_number("adj:test", "blue", 1.0);
    let mixed = resolve("channelMixer", &store).apply_pixel(pixel);
    assert!((mixed.r - 0.2).abs() < 1e-5);
    assert!((mixed.g - 0.6).abs() < 1e-5);
    assert!((mixed.b - 0.6).abs() < 1e-5);
    // Monochrome écrit le mélange dans les trois canaux.
    store.set_number("adj:test", "monochrome", 1.0);
    store.set_number("adj:test", "red", 0.3);
    store.set_number("adj:test", "green", 0.4);
    store.set_number("adj:test", "blue", 0.3);
    let mono = resolve("channelMixer", &store).apply_pixel(pixel);
    assert!((mono.r - mono.g).abs() < 1e-5 && (mono.g - mono.b).abs() < 1e-5);
}

#[test]
fn noir_et_blanc_virage() {
    let neutral = resolve("monochrome", &ControlStore::new());
    let red = neutral.apply_pixel(LinRgba::from_straight(1.0, 0.0, 0.0, 1.0));
    assert!((red.r - 0.2126).abs() < 1e-4);
    assert!((red.r - red.g).abs() < 1e-6 && (red.g - red.b).abs() < 1e-6);
    let green = neutral.apply_pixel(LinRgba::from_straight(0.0, 1.0, 0.0, 1.0));
    assert!((green.r - 0.7152).abs() < 1e-4);
    // Virage bleu.
    let mut store = ControlStore::new();
    store.set_number("adj:test", "toning", 1.0);
    store.set_number("adj:test", "tone", 0x0000_00FFu32 as f64);
    let toned =
        resolve("monochrome", &store).apply_pixel(LinRgba::from_straight(0.5, 0.5, 0.5, 1.0));
    assert!(toned.b > toned.r && toned.b > toned.g);
}

#[test]
fn remplacement_de_couleur_doux() {
    let mut store = ControlStore::new();
    store.set_number("adj:test", "target", 0xFFFF_0000u32 as f64);
    store.set_number("adj:test", "replacement", 0x0000_00FFu32 as f64);
    store.set_number("adj:test", "tolerance", 0.1);
    store.set_number("adj:test", "softness", 0.0);
    let op = resolve("colorReplace", &store);
    let red = LinRgba::from_straight(1.0, 0.0, 0.0, 1.0);
    let out = op.apply_pixel(red);
    assert!(out.b > 0.9 && out.r < 0.1);
    let green = LinRgba::from_straight(0.0, 1.0, 0.0, 1.0);
    assert_eq!(op.apply_pixel(green), green);
    // Adoucissement : un pixel intermédiaire est partiellement mélangé.
    store.set_number("adj:test", "tolerance", 0.0);
    store.set_number("adj:test", "softness", 0.5);
    let soft = resolve("colorReplace", &store);
    let intermediate = LinRgba::from_straight(
        srgb_to_linear(0.8),
        srgb_to_linear(0.2),
        srgb_to_linear(0.2),
        1.0,
    );
    let blended = soft.apply_pixel(intermediate);
    assert!(blended.b > intermediate.b && blended.b < 1.0);
    // Défauts neutres (cible = remplacement).
    assert!(resolve("colorReplace", &ControlStore::new()).is_neutral());
}

#[test]
fn remplacement_de_couleur_ne_compare_pas_le_canal_alpha() {
    // Deux couleurs ne différant que par le bleu (même alpha) ne sont pas
    // neutres : la comparaison porte sur RGB, pas sur (A, R, G).
    let mut store = ControlStore::new();
    store.set_number("adj:test", "target", 0xFFFF_0000u32 as f64);
    store.set_number("adj:test", "replacement", 0xFFFF_00FFu32 as f64);
    store.set_number("adj:test", "tolerance", 0.1);
    store.set_number("adj:test", "softness", 0.0);
    let op = resolve("colorReplace", &store);
    assert!(!op.is_neutral());
    let red = LinRgba::from_straight(1.0, 0.0, 0.0, 1.0);
    let out = op.apply_pixel(red);
    assert!(
        out.b > 0.9 && out.r > 0.9 && out.g < 0.1,
        "magenta attendu : {out:?}"
    );
}

#[test]
fn inversion_alpha_et_modes() {
    let invert = resolve("invert", &ControlStore::new());
    let black = invert.apply_pixel(LinRgba::BLACK);
    assert!((black.r - 1.0).abs() < 1e-5 && (black.a - 1.0).abs() < 1e-6);
    let white = invert.apply_pixel(LinRgba::WHITE);
    assert!(white.r < 1e-5 && white.a == 1.0);
    let color = LinRgba::from_straight(0.2, 0.4, 0.6, 0.5);
    let out = invert.apply_pixel(color);
    assert!((out.a - 0.5).abs() < 1e-6);
    assert!((out.a - color.a).abs() < 1e-6);
    // Opacité nulle : neutre.
    let mut store = ControlStore::new();
    store.set_number("adj:test", "opacity", 0.0);
    assert!(resolve("invert", &store).is_neutral());
    // Canal rouge seulement.
    let mut store = ControlStore::new();
    store.set_choice("adj:test", "channel", "Rouge");
    let red_only =
        resolve("invert", &store).apply_pixel(LinRgba::from_straight(1.0, 0.0, 0.0, 1.0));
    assert!(
        red_only.r < 1e-5 && (red_only.g - 0.0).abs() < 1e-6 && (red_only.b - 0.0).abs() < 1e-6
    );
    // Canal alpha inversé explicitement.
    let mut store = ControlStore::new();
    store.set_choice("adj:test", "channel", "Alpha");
    let alpha = resolve("invert", &store).apply_pixel(LinRgba::from_straight(0.4, 0.4, 0.4, 0.25));
    assert!((alpha.a - 0.75).abs() < 1e-5);
    // Mode de fusion : Produit avec l'inverse assombrit.
    let mut store = ControlStore::new();
    store.set_choice("adj:test", "blend", "Produit");
    store.set_number("adj:test", "opacity", 1.0);
    let multiplied = resolve("invert", &store).apply_pixel(LinRgba::from_straight(
        srgb_to_linear(0.5),
        srgb_to_linear(0.5),
        srgb_to_linear(0.5),
        1.0,
    ));
    assert!((linear_to_srgb(multiplied.r) - 0.25).abs() < 1e-3);
}

#[test]
fn posterisation_et_seuil_psd() {
    let mut store = ControlStore::new();
    store.set_number("adj:test", "levels", 4.0);
    let posterize = resolve("posterize", &store);
    assert!(!posterize.is_neutral());
    let source = LinRgba::from_straight(
        srgb_to_linear(100.0 / 255.0),
        srgb_to_linear(150.0 / 255.0),
        srgb_to_linear(200.0 / 255.0),
        1.0,
    );
    let out = posterize.apply_pixel(source);
    let encoded = [
        linear_to_srgb(out.r) * 255.0,
        linear_to_srgb(out.g) * 255.0,
        linear_to_srgb(out.b) * 255.0,
    ];
    assert!((encoded[0] - 85.0).abs() <= 1.0, "{encoded:?}");
    assert!((encoded[1] - 170.0).abs() <= 1.0, "{encoded:?}");
    assert!((encoded[2] - 255.0).abs() <= 1.0, "{encoded:?}");
    store.set_number("adj:test", "levels", 255.0);
    assert!(resolve("posterize", &store).is_neutral());

    store = ControlStore::new();
    store.set_number("adj:test", "threshold", 128.0);
    let threshold = resolve("threshold", &store);
    assert!(!threshold.is_neutral());
    let white = threshold.apply_pixel(source);
    assert!(white.r > 0.999 && white.g > 0.999 && white.b > 0.999);
    assert!((white.a - 1.0).abs() < 1e-6);
    store.set_number("adj:test", "threshold", 200.0);
    let black = resolve("threshold", &store).apply_pixel(source);
    assert!(black.r < 1e-6 && black.g < 1e-6 && black.b < 1e-6);
}

#[test]
fn lut_correspondance_et_super_resolution() {
    let mut store = ControlStore::new();
    store.set_number("adj:test", "intensity", 0.3);
    store.set_choice("adj:test", "interpolation", "Tétraédrique");
    let lut = resolve("lut", &store);
    assert!(lut.is_neutral());
    let pixel = LinRgba::from_straight(0.3, 0.5, 0.7, 1.0);
    assert_eq!(lut.apply_pixel(pixel), pixel);
    assert_eq!(lut, resolve("lut", &store));

    let mut store = ControlStore::new();
    store.set_number("adj:test", "strength", 0.2);
    store.set_choice("adj:test", "method", "Histogramme");
    let color_match = resolve("colorMatch", &store);
    assert!(color_match.is_neutral());
    assert_eq!(color_match.apply_pixel(pixel), pixel);

    // Super-résolution locale classique : non neutre en tampon, sans changer
    // de dimensions ; le moteur serveur reste une identité refusée en M8.
    let mut store = ControlStore::new();
    store.set_choice("adj:test", "factor", "×4");
    store.set_number("adj:test", "denoise", 0.0);
    let super_res = resolve("superResolution", &store);
    assert!(!super_res.is_neutral());
    // `apply_pixel` reste l'identité pour un opérateur spatial.
    assert_eq!(super_res.apply_pixel(pixel), pixel);
    let options = super_res
        .super_resolution_options()
        .expect("options de super-résolution");
    assert!((options.factor - 4.0).abs() < 1e-6);
    assert!(!options.denoise);

    // Un tampon 1×1 ne change pas après renforcement borné, mais reste borné.
    let mut buffer = [pixel];
    super_res.apply_buffer(&mut buffer, 1, 1);
    assert_bounded(&buffer);
    assert!((buffer[0].a - pixel.a).abs() < 1e-6);

    let mut server_store = ControlStore::new();
    server_store.set_choice("adj:test", "engine", "Serveur");
    let server = resolve("superResolution", &server_store);
    assert!(server.is_neutral());
    assert!(
        server.super_resolution_options().expect("options").engine
            == pixelity_core::auto_retouch::SuperResolutionEngine::Server
    );
}

#[test]
fn alpha_transparence_et_pixels_transparents() {
    let mut store = ControlStore::new();
    store.set_number("adj:test", "exposure", 1.0);
    let ops: Vec<AdjustmentOp> = vec![
        resolve("exposure", &store),
        resolve("levels", &{
            let mut s = ControlStore::new();
            s.set_number("adj:test", "gamma", 2.0);
            s
        }),
        resolve("curves", &{
            let mut s = ControlStore::new();
            s.set_number("adj:test", "strength", 0.8);
            s
        }),
        resolve("invert", &ControlStore::new()),
        resolve("monochrome", &ControlStore::new()),
        resolve("hsl", &{
            let mut s = ControlStore::new();
            s.set_number("adj:test", "saturation", 0.5);
            s
        }),
        resolve("vibrance", &{
            let mut s = ControlStore::new();
            s.set_number("adj:test", "vibrance", 0.6);
            s
        }),
    ];
    let transparent = LinRgba::TRANSPARENT;
    let partial = LinRgba::from_straight(0.3, 0.5, 0.7, 0.35);
    for op in &ops {
        assert_eq!(op.apply_pixel(transparent), transparent);
        let out = op.apply_pixel(partial);
        assert!(
            (out.a - partial.a).abs() < 1e-6,
            "alpha modifié par {}",
            op.id
        );
        assert!(out.r <= out.a + 1e-6 && out.g <= out.a + 1e-6 && out.b <= out.a + 1e-6);
        assert_bounded(&[out]);
    }
}

#[test]
fn valeurs_non_finies_et_hors_plage() {
    let mut store = ControlStore::new();
    store.set_number("adj:test", "exposure", f64::NAN);
    assert!(resolve("exposure", &store).is_neutral());
    store.set_number("adj:test", "exposure", f64::INFINITY);
    assert!(resolve("exposure", &store).is_neutral());
    store.set_number("adj:test", "exposure", 999.0);
    let clamped = resolve("exposure", &store);
    assert!(!clamped.is_neutral());
    let out = clamped.apply_pixel(LinRgba::from_straight(0.1, 0.1, 0.1, 1.0));
    assert_bounded(&[out]);
    // Choix inconnu → défaut.
    let mut store = ControlStore::new();
    store.set_choice("adj:test", "channel", "Mauve");
    let levels = resolve("levels", &store);
    assert!(levels.is_neutral());
    // Égalité avec le choix par défaut.
    assert_eq!(
        AdjustmentOp::resolve(&info("levels"), "adj:test", &store),
        resolve("levels", &ControlStore::new())
    );
}

#[test]
fn tampon_vide_et_un_pixel_tous_operateurs() {
    let mut store = ControlStore::new();
    store.set_number("adj:test", "exposure", 1.0);
    let ids = [
        "exposure",
        "whiteBalance",
        "levels",
        "curves",
        "clarity",
        "hsl",
        "vibrance",
        "colorBalance",
        "channelMixer",
        "monochrome",
        "colorReplace",
        "invert",
        "posterize",
        "threshold",
        "lut",
        "sharpen",
        "denoise",
        "deband",
        "colorMatch",
        "superResolution",
    ];
    for id in ids {
        let op = resolve(id, &ControlStore::new());
        let mut empty: Vec<LinRgba> = Vec::new();
        op.apply_buffer(&mut empty, 0, 0);
        let mut one = [LinRgba::from_straight(0.25, 0.5, 0.75, 0.8)];
        op.apply_buffer(&mut one, 1, 1);
        assert_bounded(&one);
        assert!((one[0].a - 0.8).abs() < 1e-6, "{id}");
        let out = op.apply_pixel(LinRgba::from_straight(0.25, 0.5, 0.75, 0.8));
        assert_bounded(&[out]);
    }
    // Dimensions incohérentes : aucune panique, aucun effet pour les spatiaux.
    let mut store = ControlStore::new();
    store.set_number("adj:test", "amount", 1.0);
    let sharpen = resolve("sharpen", &store);
    let mut buffer = buffer_of_three();
    let before = buffer.clone();
    sharpen.apply_buffer(&mut buffer, 10, 10);
    assert_eq!(buffer, before);
}

fn gradient_buffer(width: usize, height: usize) -> Vec<LinRgba> {
    let mut buffer = Vec::with_capacity(width * height);
    for y in 0..height {
        for x in 0..width {
            let noise = (((x * 37 + y * 91) % 17) as f32 / 17.0 - 0.5) * 0.15;
            let r = (0.2 + 0.6 * x as f32 / (width.max(2) - 1) as f32 + noise).clamp(0.0, 1.0);
            let g = (0.15 + 0.7 * y as f32 / (height.max(2) - 1) as f32).clamp(0.0, 1.0);
            let b = (0.4 + 0.2 * ((x + y) % 5) as f32 / 4.0).clamp(0.0, 1.0);
            let a = if x == 0 && y == 0 { 0.0 } else { 0.75 };
            buffer.push(LinRgba::from_straight(r, g, b, a));
        }
    }
    buffer
}

#[test]
fn operations_spatiales_deterministes_et_bornees() {
    let width = 9u32;
    let height = 7u32;
    let ids = ["clarity", "sharpen", "denoise", "deband"];
    for id in ids {
        let mut store = ControlStore::new();
        match id {
            "clarity" => {
                store.set_number("adj:test", "clarity", 0.8);
                store.set_number("adj:test", "texture", -0.5);
                store.set_choice("adj:test", "range", "Tout");
            }
            "sharpen" => {
                store.set_number("adj:test", "amount", 1.2);
                store.set_number("adj:test", "radius", 1.5);
                store.set_number("adj:test", "threshold", 0.0);
            }
            "denoise" => {
                store.set_number("adj:test", "luminance", 0.8);
                store.set_number("adj:test", "chroma", 0.9);
                store.set_number("adj:test", "detail", 0.2);
            }
            "deband" => {
                store.set_number("adj:test", "strength", 0.9);
                store.set_number("adj:test", "preserveDetail", 0.2);
            }
            _ => unreachable!(),
        }
        let op = resolve(id, &store);
        let mut a = gradient_buffer(width as usize, height as usize);
        let mut b = a.clone();
        let original = a.clone();
        op.apply_buffer(&mut a, width, height);
        op.apply_buffer(&mut b, width, height);
        assert_eq!(a, b, "{id} doit être déterministe");
        assert_bounded(&a);
        for (before, after) in original.iter().zip(a.iter()) {
            assert!((before.a - after.a).abs() < 1e-6, "{id} alpha");
            if before.a == 0.0 {
                assert_eq!(before, after, "{id} pixel transparent");
            }
        }
        // La version pixel à pixel est neutre pour les opérateurs spatiaux.
        let sample = original[5];
        assert_eq!(op.apply_pixel(sample), sample);
    }
}

#[test]
fn operations_spatiales_ont_un_effet_visible() {
    let width = 9u32;
    let height = 9u32;
    for (id, control, value) in [
        ("clarity", "clarity", 1.0),
        ("clarity", "texture", 1.0),
        ("sharpen", "amount", 1.5),
        ("denoise", "luminance", 1.0),
        ("deband", "strength", 1.0),
    ] {
        let mut store = ControlStore::new();
        store.set_number("adj:test", control, value);
        if id == "sharpen" {
            store.set_number("adj:test", "threshold", 0.0);
        }
        let op = resolve(id, &store);
        let mut buffer = gradient_buffer(width as usize, height as usize);
        let original = buffer.clone();
        op.apply_buffer(&mut buffer, width, height);
        let changed = original
            .iter()
            .zip(buffer.iter())
            .any(|(a, b)| (a.r - b.r).abs() > 1e-4 || (a.g - b.g).abs() > 1e-4);
        assert!(changed, "{id}/{control} doit modifier l'image");
    }
}

#[test]
fn exposant_de_retour_rgba8_stable() {
    // Une inversion puis une inversion redonne la couleur sRGB d'origine.
    let invert = resolve("invert", &ControlStore::new());
    let original = Rgba8::new(37, 142, 211, 255);
    let linear = original.to_linear_premultiplied();
    let inverted = invert.apply_pixel(linear);
    let back = invert.apply_pixel(inverted);
    let recovered = Rgba8::from_linear_premultiplied(back);
    assert!((recovered.r as i32 - original.r as i32).abs() <= 1);
    assert!((recovered.g as i32 - original.g as i32).abs() <= 1);
    assert!((recovered.b as i32 - original.b as i32).abs() <= 1);
}

#[test]
fn courbes_psd_a_points_par_canal() {
    let mut store = ControlStore::new();
    store.set_number("adj:test", "psd.curves.red.0.x", 0.0);
    store.set_number("adj:test", "psd.curves.red.0.y", 1.0);
    store.set_number("adj:test", "psd.curves.red.1.x", 1.0);
    store.set_number("adj:test", "psd.curves.red.1.y", 0.0);
    let op = resolve("curves", &store);
    assert!(!op.is_neutral());

    let pixel = LinRgba::from_straight(0.3, 0.4, 0.5, 1.0);
    let out = op.apply_pixel(pixel);
    let expected_red = srgb_to_linear(1.0 - linear_to_srgb(0.3));
    assert!((out.r - expected_red).abs() < 1e-5, "rouge: {out:?}");
    assert!((out.g - 0.4).abs() < 1e-5, "vert inchangé: {out:?}");
    assert!((out.b - 0.5).abs() < 1e-5, "bleu inchangé: {out:?}");

    // Le chemin tampon préconstruit les échantillonneurs et donne le même pixel.
    let mut buffer = vec![pixel];
    op.apply_buffer(&mut buffer, 1, 1);
    assert!((buffer[0].r - out.r).abs() < 1e-5);
    assert!((buffer[0].g - out.g).abs() < 1e-5);
    assert!((buffer[0].b - out.b).abs() < 1e-5);

    // Courbe composite : inversion RVB complète.
    let mut composite = ControlStore::new();
    composite.set_number("adj:test", "psd.curves.rgb.0.x", 0.0);
    composite.set_number("adj:test", "psd.curves.rgb.0.y", 1.0);
    composite.set_number("adj:test", "psd.curves.rgb.1.x", 1.0);
    composite.set_number("adj:test", "psd.curves.rgb.1.y", 0.0);
    let op = resolve("curves", &composite);
    let out = op.apply_pixel(LinRgba::from_straight(0.3, 0.4, 0.5, 1.0));
    assert!((out.r - srgb_to_linear(1.0 - linear_to_srgb(0.3))).abs() < 1e-5);
    assert!((out.g - srgb_to_linear(1.0 - linear_to_srgb(0.4))).abs() < 1e-5);
    assert!((out.b - srgb_to_linear(1.0 - linear_to_srgb(0.5))).abs() < 1e-5);
}

#[test]
fn niveaux_psd_par_canal_et_composite() {
    // Canal rouge : entrée [0, 0.6] étirée sur [0, 1], vert et bleu inchangés.
    let mut store = ControlStore::new();
    store.set_number("adj:test", "psd.levels.red.inBlack", 0.0);
    store.set_number("adj:test", "psd.levels.red.inWhite", 0.6);
    store.set_number("adj:test", "psd.levels.red.gamma", 1.0);
    store.set_number("adj:test", "psd.levels.red.outBlack", 0.0);
    store.set_number("adj:test", "psd.levels.red.outWhite", 1.0);
    let op = resolve("levels", &store);
    assert!(!op.is_neutral());
    let out = op.apply_pixel(LinRgba::from_straight(0.6, 0.6, 0.6, 1.0));
    assert!((out.r - 1.0).abs() < 1e-5, "rouge étiré: {out:?}");
    assert!((out.g - 0.6).abs() < 1e-5);
    assert!((out.b - 0.6).abs() < 1e-5);

    // Composite : entrée [0.2, 0.8] sur tous les canaux.
    let mut composite = ControlStore::new();
    composite.set_number("adj:test", "psd.levels.rgb.inBlack", 0.2);
    composite.set_number("adj:test", "psd.levels.rgb.inWhite", 0.8);
    let op = resolve("levels", &composite);
    let low = op.apply_pixel(LinRgba::from_straight(0.2, 0.2, 0.2, 1.0));
    assert!(low.r.abs() < 1e-5 && low.g.abs() < 1e-5 && low.b.abs() < 1e-5);
    let high = op.apply_pixel(LinRgba::from_straight(0.8, 0.8, 0.8, 1.0));
    assert!((high.r - 1.0).abs() < 1e-5);
    assert!((high.g - 1.0).abs() < 1e-5);
    assert!((high.b - 1.0).abs() < 1e-5);
}

#[test]
fn hsl_psd_maitre_et_plages_chromatiques() {
    // Maître : saturation -1 sur une couleur donne un gris (R = V = B).
    let mut store = ControlStore::new();
    store.set_number("adj:test", "psd.hsl.master.saturation", -1.0);
    let op = resolve("hsl", &store);
    assert!(!op.is_neutral());
    let out = op.apply_pixel(LinRgba::from_straight(0.8, 0.3, 0.1, 1.0));
    assert!(
        (out.r - out.g).abs() < 1e-5 && (out.g - out.b).abs() < 1e-5,
        "{out:?}"
    );

    // Plage rouge : rotation de teinte de 120° sur un rouge pur, bleu inchangé.
    let mut range = ControlStore::new();
    range.set_number("adj:test", "psd.hsl.reds.hue", 120.0);
    let op = resolve("hsl", &range);
    let red = op.apply_pixel(LinRgba::from_straight(srgb_to_linear(1.0), 0.0, 0.0, 1.0));
    assert!(red.g > red.r && red.g > 0.5, "rouge tourné: {red:?}");
    let blue = op.apply_pixel(LinRgba::from_straight(0.0, 0.0, srgb_to_linear(1.0), 1.0));
    assert!(blue.b > 0.95 && blue.r < 1e-5, "bleu inchangé: {blue:?}");
}

#[test]
fn melangeur_de_canaux_psd_matrice_et_monochrome() {
    // Échange rouge/vert via la matrice PSD 3×3.
    let mut store = ControlStore::new();
    store.set_number("adj:test", "psd.mixer.red.red", 0.0);
    store.set_number("adj:test", "psd.mixer.red.green", 1.0);
    let op = resolve("channelMixer", &store);
    assert!(!op.is_neutral());
    let out = op.apply_pixel(LinRgba::from_straight(0.2, 0.4, 0.6, 1.0));
    assert!((out.r - 0.4).abs() < 1e-5, "{out:?}");
    assert!((out.g - 0.4).abs() < 1e-5, "{out:?}");
    assert!((out.b - 0.6).abs() < 1e-5, "{out:?}");

    // Monochrome : coefficients gris PSD, sortie grise.
    let mut mono = ControlStore::new();
    mono.set_number("adj:test", "psd.mixer.monochrome", 1.0);
    mono.set_number("adj:test", "psd.mixer.gray.red", 0.3);
    mono.set_number("adj:test", "psd.mixer.gray.green", 0.59);
    mono.set_number("adj:test", "psd.mixer.gray.blue", 0.11);
    let op = resolve("channelMixer", &mono);
    let out = op.apply_pixel(LinRgba::from_straight(0.2, 0.4, 0.6, 1.0));
    let expected = 0.3 * 0.2 + 0.59 * 0.4 + 0.11 * 0.6;
    assert!((out.r - expected).abs() < 1e-5, "{out:?}");
    assert!((out.g - expected).abs() < 1e-5);
    assert!((out.b - expected).abs() < 1e-5);
}

#[test]
fn etalonnage_psd_plages_et_luminosite() {
    // Ombres : +cyanRed pousse le rouge vers +0.25 sur un pixel sombre.
    let mut store = ControlStore::new();
    store.set_number("adj:test", "psd.colorBalance.shadows.cyanRed", 1.0);
    store.set_number("adj:test", "psd.colorBalance.preserveLuminosity", 0.0);
    let op = resolve("colorBalance", &store);
    assert!(!op.is_neutral());
    let dark = op.apply_pixel(LinRgba::from_straight(0.05, 0.05, 0.05, 1.0));
    assert!(
        (dark.r - 0.05 - 0.25 * (0.95f32).powi(2)).abs() < 1e-4,
        "{dark:?}"
    );
    // Un pixel clair reste presque inchangé (poids des ombres faible).
    let light = op.apply_pixel(LinRgba::from_straight(0.9, 0.9, 0.9, 1.0));
    assert!((light.r - 0.9).abs() < 1e-2, "{light:?}");

    // Préservation de la luminosité : le luma reste proche de l'original.
    let mut preserve = ControlStore::new();
    preserve.set_number("adj:test", "psd.colorBalance.midtones.yellowBlue", 1.0);
    let op = resolve("colorBalance", &preserve);
    let source = [0.2f32, 0.3, 0.4];
    let out = op.apply_pixel(LinRgba::from_straight(0.2, 0.3, 0.4, 1.0));
    let luma = |rgb: [f32; 3]| 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
    assert!(
        (luma([out.r, out.g, out.b]) - luma(source)).abs() < 1e-4,
        "{out:?}"
    );
}

#[test]
fn noir_et_blanc_psd_six_plages() {
    let red = ColorProfileSrgb::srgb_linear([1.0, 0.0, 0.0]);
    let mut store = ControlStore::new();
    store.set_number("adj:test", "psd.bw.red", 0.8);
    let op = resolve("monochrome", &store);
    assert!(!op.is_neutral());
    let base = resolve("monochrome", &ControlStore::new());
    let out = op.apply_pixel(LinRgba::from_straight(red[0], red[1], red[2], 1.0));
    let baseline = base.apply_pixel(LinRgba::from_straight(red[0], red[1], red[2], 1.0));
    assert!(
        out.r > baseline.r + 0.05,
        "rouge éclairci: {out:?} vs {baseline:?}"
    );
    assert!((out.r - out.g).abs() < 1e-6 && (out.g - out.b).abs() < 1e-6);

    // Un gris n'est pas affecté par les curseurs chromatiques.
    let gray = op.apply_pixel(LinRgba::from_straight(0.5, 0.5, 0.5, 1.0));
    assert!((gray.r - 0.5).abs() < 1e-5, "{gray:?}");
}

struct ColorProfileSrgb;
impl ColorProfileSrgb {
    fn srgb_linear(encoded: [f32; 3]) -> [f32; 3] {
        [
            srgb_to_linear(encoded[0]),
            srgb_to_linear(encoded[1]),
            srgb_to_linear(encoded[2]),
        ]
    }
}
