use std::sync::Arc;

use imagin_core::paint::PointerSample;
use imagin_core::retouch::{RetouchKind, RetouchSettings, RetouchStroke};
use imagin_core::tile::TileGrid;
use imagin_core::{linear_to_srgb_u8, srgb_u8_to_linear, Rect, Rgba8};

const ALL_KINDS: [RetouchKind; 9] = [
    RetouchKind::Clone,
    RetouchKind::Repair,
    RetouchKind::Smudge,
    RetouchKind::Dodge,
    RetouchKind::Burn,
    RetouchKind::Sharpen,
    RetouchKind::Soften,
    RetouchKind::Saturate,
    RetouchKind::Warp,
];

fn sample(x: f32, y: f32) -> PointerSample {
    PointerSample {
        x,
        y,
        pressure: 1.0,
        tilt_x: 0.0,
        tilt_y: 0.0,
    }
}

fn settings(kind: RetouchKind) -> RetouchSettings {
    RetouchSettings {
        kind,
        size: 16.0,
        hardness: 1.0,
        strength: 1.0,
        exposure: 1.0,
        range: "Tons moyens".to_string(),
        smoothing: 0.0,
        spacing: 1.0,
        pressure_sensitivity: 0.0,
        finger: false,
        aligned: true,
        sample_all: false,
        repair_mode: "Réparation".to_string(),
        warp_mode: "Pousser".to_string(),
    }
}

fn unlimited() -> RetouchSettings {
    RetouchSettings {
        smoothing: 0.0,
        pressure_sensitivity: 0.0,
        ..RetouchSettings::default()
    }
}

fn apply_with_color(
    base: &TileGrid,
    settings: RetouchSettings,
    color: Rgba8,
    points: &[PointerSample],
    selection: Option<Arc<TileGrid>>,
) -> (TileGrid, Rect) {
    let width = base.width();
    let height = base.height();
    let mut target = base.clone();
    let mut stroke = RetouchStroke::new(width, height, settings, color, selection);
    let mut dirty = Rect::empty();
    if let Some(first) = points.first() {
        dirty = dirty.union(&stroke.begin(*first, base, &mut target));
        for point in &points[1..] {
            dirty = dirty.union(&stroke.update(*point, base, &mut target));
        }
        dirty = dirty.union(&stroke.finish(base, &mut target));
    }
    (target, dirty)
}

fn apply(
    base: &TileGrid,
    settings: RetouchSettings,
    points: &[PointerSample],
    selection: Option<Arc<TileGrid>>,
) -> (TileGrid, Rect) {
    apply_with_color(base, settings, Rgba8::WHITE, points, selection)
}

fn single_dab(base: &TileGrid, settings: RetouchSettings, x: f32, y: f32) -> (TileGrid, Rect) {
    apply(base, settings, &[sample(x, y)], None)
}

fn textured_base(width: u32, height: u32) -> TileGrid {
    TileGrid::from_fn(width, height, |x, y| {
        let v = (x * 37 + y * 91 + x * y * 13) % 256;
        Rgba8::rgb(
            v as u8,
            ((v * 3 + x * 17) % 256) as u8,
            ((v * 7 + y * 23) % 256) as u8,
        )
    })
}

fn luma(pixel: Rgba8) -> f32 {
    0.2126 * pixel.r as f32 + 0.7152 * pixel.g as f32 + 0.0722 * pixel.b as f32
}

#[test]
fn defaults_et_reglages_sanitises() {
    let defaults = RetouchSettings::default();
    assert_eq!(defaults.kind, RetouchKind::Clone);
    assert_eq!(defaults.size, 40.0);
    assert_eq!(defaults.hardness, 0.7);
    assert_eq!(defaults.strength, 0.5);
    assert_eq!(defaults.exposure, 0.5);
    assert_eq!(defaults.range, "Tons moyens");
    assert_eq!(defaults.smoothing, 0.2);
    assert_eq!(defaults.spacing, 0.10);
    assert_eq!(defaults.pressure_sensitivity, 0.6);
    assert!(!defaults.finger);
    assert_eq!(defaults.warp_mode, "Pousser");

    // Réglages non finis ou hors bornes : le moteur reste déterministe et
    // borné sans paniquer.
    let base = textured_base(64, 64);
    for kind in ALL_KINDS {
        let mut dirty_settings = settings(kind);
        dirty_settings.size = f32::NAN;
        dirty_settings.hardness = f32::INFINITY;
        dirty_settings.strength = -5.0;
        dirty_settings.exposure = f32::NAN;
        dirty_settings.spacing = f32::NEG_INFINITY;
        dirty_settings.smoothing = 10.0;
        dirty_settings.pressure_sensitivity = f32::NAN;
        dirty_settings.range = "inconnu".to_string();
        dirty_settings.warp_mode = "inconnu".to_string();
        let (target, _) = single_dab(&base, dirty_settings, 32.0, 32.0);
        assert_eq!(target.width(), 64);
        assert_eq!(target.height(), 64);
    }

    // Taille négative et dimensions nulles : aucune panique, aucun effet.
    let empty = TileGrid::new(0, 0);
    let mut target = empty.clone();
    let mut stroke = RetouchStroke::new(0, 0, unlimited(), Rgba8::WHITE, None);
    assert!(stroke
        .begin(sample(0.0, 0.0), &empty, &mut target)
        .is_empty());
    assert!(stroke
        .update(sample(4.0, 4.0), &empty, &mut target)
        .is_empty());
    assert!(stroke.finish(&empty, &mut target).is_empty());
    assert_eq!(target, empty);

    let tiny = TileGrid::new(8, 8);
    let snapshot = tiny.clone();
    let mut target = tiny.clone();
    let mut stroke = RetouchStroke::new(8, 8, unlimited(), Rgba8::WHITE, None);
    assert!(stroke.finish(&tiny, &mut target).is_empty());
    // Base transparente : un clonage ne matérialise rien (source transparente).
    assert!(stroke
        .begin(sample(4.0, 4.0), &tiny, &mut target)
        .is_empty());
    assert_eq!(target, snapshot);
}

#[test]
fn esquivé_et_brulage_avec_plages_de_luminance() {
    let base = TileGrid::from_fn(64, 64, |x, _| {
        let value = if x < 21 {
            12
        } else if x < 43 {
            128
        } else {
            245
        };
        Rgba8::new(value, value, value, 180)
    });
    let dark = base.get(10, 32);
    let mid = base.get(32, 32);
    let bright = base.get(54, 32);

    // Tons moyens : le gris moyen bouge le plus, le noir profond reste intact.
    let mut s = settings(RetouchKind::Dodge);
    s.size = 56.0;
    s.range = "Tons moyens".to_string();
    let (target, dirty) = single_dab(&base, s, 32.5, 32.5);
    assert!(!dirty.is_empty());
    assert_eq!(target.get(10, 32), dark);
    assert!(luma(target.get(32, 32)) > luma(mid));
    let mid_delta = luma(target.get(32, 32)) - luma(mid);
    let bright_delta = luma(target.get(54, 32)) - luma(bright);
    assert!(mid_delta > bright_delta);
    assert_eq!(target.get(32, 32).a, 180);
    assert_eq!(target.get(0, 0), base.get(0, 0));

    // Ombres : les ombres s'éclaircissent préférentiellement aux hautes lumières.
    let mut s = settings(RetouchKind::Dodge);
    s.size = 56.0;
    s.range = "Ombres".to_string();
    let (target, _) = single_dab(&base, s, 32.5, 32.5);
    let shadow_delta = luma(target.get(10, 32)) - luma(dark);
    let highlight_delta = luma(target.get(54, 32)) - luma(bright);
    assert!(shadow_delta > 0.0);
    assert!(shadow_delta > highlight_delta);
    assert_eq!(target.get(10, 32).a, 180);

    // Hautes lumières : le blanc se brûle, le noir profond reste intact.
    let mut s = settings(RetouchKind::Burn);
    s.size = 56.0;
    s.range = "Hautes lumières".to_string();
    let (target, _) = single_dab(&base, s, 32.5, 32.5);
    assert_eq!(target.get(10, 32), dark);
    assert!(luma(target.get(54, 32)) < luma(bright));
    assert_eq!(target.get(54, 32).a, 180);

    // Brûlage global : les tons moyens s'assombrissent, alpha préservé.
    let mut s = settings(RetouchKind::Burn);
    s.size = 56.0;
    s.range = "Tons moyens".to_string();
    let (target, _) = single_dab(&base, s, 32.5, 32.5);
    assert!(luma(target.get(32, 32)) < luma(mid));
    assert_eq!(target.get(32, 32).a, 180);

    // Exposition nulle : aucun changement.
    let mut s = settings(RetouchKind::Dodge);
    s.exposure = 0.0;
    let (target, dirty) = single_dab(&base, s, 32.0, 32.0);
    assert_eq!(target, base);
    assert!(dirty.is_empty());
}

#[test]
fn saturation_et_vibrance_positive() {
    let color = Rgba8::new(160, 80, 60, 200);
    let base = TileGrid::from_fn(64, 64, |_, _| color);
    let (target, dirty) = single_dab(&base, settings(RetouchKind::Saturate), 32.0, 32.0);
    assert!(!dirty.is_empty());
    let center = target.get(32, 32);
    let spread = |p: Rgba8| {
        let max = p.r.max(p.g).max(p.b) as i32;
        let min = p.r.min(p.g).min(p.b) as i32;
        max - min
    };
    assert!(spread(center) > spread(color), "{center:?}");
    assert_eq!(center.a, 200);
    assert_eq!(target.get(0, 0), color);

    // Un gris neutre n'est pas modifié par la saturation.
    let gray = TileGrid::from_fn(64, 64, |_, _| Rgba8::new(120, 120, 120, 255));
    let (target, dirty) = single_dab(&gray, settings(RetouchKind::Saturate), 32.0, 32.0);
    assert_eq!(target.get(32, 32), gray.get(32, 32));
    assert!(dirty.is_empty());

    // Force nulle : no-op.
    let mut s = settings(RetouchKind::Saturate);
    s.strength = 0.0;
    let (target, dirty) = single_dab(&base, s, 32.0, 32.0);
    assert_eq!(target, base);
    assert!(dirty.is_empty());
}

#[test]
fn nettete_et_adoucissement_3x3() {
    // Mire à courbure douce : le flou gaussien diffère du centre sans que le
    // pixel soit déjà au min/max local (le clamp 3×3 borne les halos).
    let base = TileGrid::from_fn(64, 64, |x, _| {
        let value = ((x * x) / 8).min(200) as u8;
        Rgba8::rgb(value, value, value)
    });
    let center = base.get(32, 32);
    let local_min = base.get(31, 32).r;
    let local_max = base.get(33, 32).r;

    let (sharp, dirty) = single_dab(&base, settings(RetouchKind::Sharpen), 32.0, 32.0);
    assert!(!dirty.is_empty());
    let sharp_center = sharp.get(32, 32);
    assert!(
        sharp_center.r < center.r,
        "détail accentué vers le bas : {sharp_center:?} vs {center:?}"
    );
    assert!(
        sharp_center.r >= local_min && sharp_center.r <= local_max,
        "halo borné par le 3×3 : {sharp_center:?} dans [{local_min}, {local_max}]"
    );
    assert!(sharp.get(31, 32).r >= base.get(30, 32).r.min(base.get(31, 32).r));
    assert_eq!(sharp.get(0, 0), base.get(0, 0));
    assert_eq!(sharp_center.a, 255);

    let (soft, dirty) = single_dab(&base, settings(RetouchKind::Soften), 32.0, 32.0);
    assert!(!dirty.is_empty());
    let soft_center = soft.get(32, 32);
    assert!(
        soft_center.r > center.r,
        "adoucissement vers le flou : {soft_center:?} vs {center:?}"
    );
    assert!(soft_center.r <= local_max);
    assert_eq!(soft.get(0, 0), base.get(0, 0));

    // Force nulle : no-op pour les deux.
    for kind in [RetouchKind::Sharpen, RetouchKind::Soften] {
        let mut s = settings(kind);
        s.strength = 0.0;
        let (target, dirty) = single_dab(&base, s, 32.0, 32.0);
        assert_eq!(target, base);
        assert!(dirty.is_empty());
    }
}

#[test]
fn clone_copie_un_decalage_stable_et_ignore_la_source_transparente() {
    let base = TileGrid::from_fn(64, 64, |x, y| {
        Rgba8::new((x * 2) as u8, (y * 2) as u8, 50, 200)
    });
    let snapshot = base.clone();
    let mut s = settings(RetouchKind::Clone);
    s.size = 12.13; // arrondi à 12 px de décalage
    let (target, dirty) = single_dab(&base, s, 32.5, 32.5);
    assert_eq!(base, snapshot, "la base ne doit jamais être mutée");
    assert!(!dirty.is_empty());
    // Centre : source exactement à (32 + 12, 32) car le pixel central est
    // entièrement couvert et le décalage est stable.
    let source = base.get(44, 32);
    assert_eq!(target.get(32, 32), source);
    assert_eq!(target.get(32, 32).a, 200);
    assert_eq!(target.get(0, 0), base.get(0, 0));
    assert_ne!(target, base);

    // Source transparente : le pixel cible n'est pas modifié.
    let transparent_source = TileGrid::from_fn(64, 64, |x, _| {
        if x < 32 {
            Rgba8::rgb(200, 100, 50)
        } else {
            Rgba8::TRANSPARENT
        }
    });
    let mut s = settings(RetouchKind::Clone);
    s.size = 12.0;
    let (target, dirty) = single_dab(&transparent_source, s, 16.5, 32.5);
    // Le décalage choisi est +12 : la zone source (x >= 28) est transparente.
    assert_eq!(target.get(16, 32), transparent_source.get(16, 32));
    assert_eq!(target.get(16, 32).a, 255);
    assert!(dirty.is_empty());
}

#[test]
fn repair_bouche_un_trou_avec_l_anneau_et_preserve_alpha() {
    let base = TileGrid::from_fn(64, 64, |x, y| {
        let dx = x as i32 - 32;
        let dy = y as i32 - 32;
        if (-3..=3).contains(&dx) && (-3..=3).contains(&dy) {
            Rgba8::new(250, 10, 10, 200)
        } else {
            Rgba8::new(0, 0, 255, 200)
        }
    });
    let snapshot = base.clone();
    let mut s = settings(RetouchKind::Repair);
    s.size = 14.0;
    let (target, dirty) = single_dab(&base, s, 32.5, 32.5);
    assert_eq!(base, snapshot);
    assert!(!dirty.is_empty());
    let center = target.get(32, 32);
    assert_eq!(center, Rgba8::new(0, 0, 255, 200));
    assert_eq!(target.get(0, 0), base.get(0, 0));
    assert_ne!(target.get(32, 32), base.get(32, 32));
}

#[test]
fn smudge_etale_la_couleur_le_long_du_trait() {
    let base = TileGrid::from_fn(64, 64, |x, _| {
        if x < 32 {
            Rgba8::rgb(220, 30, 30)
        } else {
            Rgba8::rgb(30, 30, 220)
        }
    });
    let snapshot = base.clone();
    let mut s = settings(RetouchKind::Smudge);
    s.size = 10.0;
    s.spacing = 1.0;
    let points = [sample(24.0, 32.0), sample(42.0, 32.0)];
    let (target, dirty) = apply(&base, s.clone(), &points, None);
    assert_eq!(base, snapshot);
    assert!(!dirty.is_empty());
    // Le rouge de la zone gauche est entraîné dans la zone bleue.
    let dragged = target.get(34, 32);
    assert!(
        dragged.r > 30,
        "rouge attendu dans la traînée : {dragged:?}"
    );
    assert_eq!(target.get(0, 0), base.get(0, 0));
    assert_eq!(dragged.a, 255);

    // Option doigt : résultat légèrement différent, déterministe.
    let finger_base = textured_base(64, 64);
    let mut finger = s.clone();
    finger.finger = true;
    let (plain_textured, _) = apply(&finger_base, s, &points, None);
    let (with_finger, _) = apply(&finger_base, finger, &points, None);
    assert_ne!(with_finger, plain_textured);

    // Force nulle : no-op.
    let mut zero = settings(RetouchKind::Smudge);
    zero.strength = 0.0;
    let (target, dirty) = apply(&base, zero, &points, None);
    assert_eq!(target, base);
    assert!(dirty.is_empty());
}

#[test]
fn warp_modes_deforment_dans_la_bonne_direction() {
    // Dégradé horizontal lisible pour Pousser / Tirer.
    let gradient = TileGrid::from_fn(64, 64, |x, y| {
        Rgba8::new((x * 3) as u8, (y * 3) as u8, 128, 255)
    });
    let center = gradient.get(32, 32);

    let drag = [sample(24.5, 32.5), sample(40.5, 32.5)];
    let mut push = settings(RetouchKind::Warp);
    push.size = 16.0;
    push.spacing = 0.25;
    push.warp_mode = "Pousser".to_string();
    let (pushed, dirty) = apply(&gradient, push, &drag, None);
    assert!(!dirty.is_empty());
    assert!(
        pushed.get(32, 32).r < center.r,
        "pousser entraîne le contenu vers la droite"
    );
    assert_eq!(pushed.get(0, 0), gradient.get(0, 0));

    let mut pull = settings(RetouchKind::Warp);
    pull.size = 16.0;
    pull.spacing = 0.25;
    pull.warp_mode = "Tirer".to_string();
    let (pulled, _) = apply(&gradient, pull, &drag, None);
    assert!(
        pulled.get(32, 32).r > center.r,
        "tirer entraîne le contenu vers la gauche"
    );

    // Disque rouge sur fond bleu pour Contracter / Expanser.
    let disk = TileGrid::from_fn(64, 64, |x, y| {
        let dx = x as f32 + 0.5 - 32.5;
        let dy = y as f32 + 0.5 - 32.5;
        if dx * dx + dy * dy <= 16.0 {
            Rgba8::rgb(255, 0, 0)
        } else {
            Rgba8::rgb(0, 0, 255)
        }
    });
    let mut contract = settings(RetouchKind::Warp);
    contract.size = 32.0;
    contract.warp_mode = "Contracter".to_string();
    let (contracted, _) = single_dab(&disk, contract, 32.5, 32.5);
    assert_eq!(disk.get(35, 32), Rgba8::rgb(255, 0, 0));
    assert!(contracted.get(35, 32).b > 0, "le disque se contracte");

    let mut expand = settings(RetouchKind::Warp);
    expand.size = 32.0;
    expand.warp_mode = "Expanser".to_string();
    let (expanded, _) = single_dab(&disk, expand, 32.5, 32.5);
    assert_eq!(disk.get(37, 32), Rgba8::rgb(0, 0, 255));
    assert_eq!(expanded.get(37, 32), Rgba8::rgb(255, 0, 0));

    // Tourner : rotation locale visible, base immuable, bord extérieur intact.
    let quadrants = TileGrid::from_fn(64, 64, |x, y| {
        if x >= 32 && y < 32 {
            Rgba8::rgb(255, 0, 0)
        } else if x >= 32 {
            Rgba8::rgb(0, 255, 0)
        } else if y < 32 {
            Rgba8::rgb(0, 0, 255)
        } else {
            Rgba8::rgb(255, 255, 0)
        }
    });
    let snapshot = quadrants.clone();
    let mut turn = settings(RetouchKind::Warp);
    turn.size = 20.0;
    turn.warp_mode = "Tourner".to_string();
    let (turned, dirty) = single_dab(&quadrants, turn, 32.5, 32.5);
    assert_eq!(quadrants, snapshot);
    assert!(!dirty.is_empty());
    assert_ne!(turned.get(35, 32), quadrants.get(35, 32));
    assert_eq!(turned.get(0, 0), quadrants.get(0, 0));
    assert_eq!(turned.get(35, 32).a, 255);

    // Force nulle : no-op.
    let mut zero = settings(RetouchKind::Warp);
    zero.strength = 0.0;
    let (target, dirty) = single_dab(&quadrants, zero, 32.5, 32.5);
    assert_eq!(target, quadrants);
    assert!(dirty.is_empty());
}

#[test]
fn selection_limite_les_modifications() {
    let base = TileGrid::from_fn(64, 64, |_, _| Rgba8::rgb(100, 110, 120));
    let half_selection = Arc::new(TileGrid::from_fn(64, 64, |x, _| {
        if x < 32 {
            Rgba8::new(255, 0, 0, 255)
        } else {
            Rgba8::TRANSPARENT
        }
    }));
    let mut s = settings(RetouchKind::Dodge);
    s.size = 24.0;
    let (target, dirty) = apply(
        &base,
        s.clone(),
        &[sample(32.0, 32.0)],
        Some(half_selection),
    );
    assert!(!dirty.is_empty());
    assert!(dirty.right() <= 32);
    assert_eq!(target.get(28, 32).a, 255);
    assert!(target.get(28, 32) != base.get(28, 32));
    assert_eq!(target.get(32, 32), base.get(32, 32));
    assert_eq!(target.get(40, 32), base.get(40, 32));

    // Couverture partielle du masque : moindre effet que le masque plein.
    let half_alpha = Arc::new(TileGrid::from_fn(64, 64, |_, _| Rgba8::new(128, 0, 0, 255)));
    let (partial, _) = apply(&base, s, &[sample(32.0, 32.0)], Some(half_alpha));
    let (full, _) = single_dab(&base, settings(RetouchKind::Dodge), 32.0, 32.0);
    assert!(luma(partial.get(32, 32)) > luma(base.get(32, 32)));
    assert!(luma(partial.get(32, 32)) < luma(full.get(32, 32)));
}

#[test]
fn pression_reduit_taille_et_effet() {
    let base = TileGrid::from_fn(64, 64, |_, _| Rgba8::rgb(90, 120, 150));
    let mut s = settings(RetouchKind::Dodge);
    s.size = 20.0;
    s.pressure_sensitivity = 1.0;

    let mut high_sample = sample(32.0, 32.0);
    high_sample.pressure = 1.0;
    let (high, _) = apply(&base, s.clone(), &[high_sample], None);

    let mut low_sample = sample(32.0, 32.0);
    low_sample.pressure = 0.2;
    let (low, _) = apply(&base, s, &[low_sample], None);

    assert!(luma(high.get(32, 32)) > luma(low.get(32, 32)));
    // À 6 px du centre, la pression forte couvre encore, la faible non.
    assert_ne!(high.get(38, 32), base.get(38, 32));
    assert_eq!(low.get(38, 32), base.get(38, 32));
}

#[test]
fn determinisme_et_base_immuable_pour_tous_les_outils() {
    let base = textured_base(96, 96);
    let snapshot = base.clone();
    let points = [sample(24.0, 32.0), sample(32.0, 30.0), sample(44.0, 34.0)];
    for kind in ALL_KINDS {
        let mut s = settings(kind);
        s.size = 12.0;
        s.spacing = 0.5;
        s.smoothing = 0.3;
        s.hardness = 0.6;
        let run = || {
            let mut target = base.clone();
            let mut stroke = RetouchStroke::new(96, 96, s.clone(), Rgba8::WHITE, None);
            let mut dirty = stroke.begin(points[0], &base, &mut target);
            for point in &points[1..] {
                dirty = dirty.union(&stroke.update(*point, &base, &mut target));
            }
            dirty = dirty.union(&stroke.finish(&base, &mut target));
            let second_finish = stroke.finish(&base, &mut target);
            assert!(second_finish.is_empty());
            (target, dirty, stroke.dabs())
        };
        let (first_target, first_dirty, first_dabs) = run();
        let (second_target, second_dirty, second_dabs) = run();
        assert_eq!(first_target, second_target, "déterminisme {:?}", kind);
        assert_eq!(first_dirty, second_dirty, "sale {:?}", kind);
        assert_eq!(first_dabs, second_dabs, "touches {:?}", kind);
        assert_eq!(base, snapshot, "base immuable {:?}", kind);
        assert_ne!(first_target, base, "effet attendu {:?}", kind);
        assert!(first_dabs > 1, "plusieurs touches {:?}", kind);
        assert!(first_dirty.x >= 0 && first_dirty.y >= 0);
        assert!(first_dirty.right() <= 96 && first_dirty.bottom() <= 96);
    }
}

#[test]
fn bords_hors_canevas_et_aucun_effet_hors_touche() {
    let base = textured_base(64, 64);
    // Touche à moitié hors du canevas en haut à gauche : clipping sans panique.
    let mut s = settings(RetouchKind::Burn);
    s.size = 20.0;
    let (target, dirty) = single_dab(&base, s.clone(), -2.0, -3.0);
    assert!(!dirty.is_empty());
    assert!(dirty.x >= 0 && dirty.y >= 0);
    assert!(dirty.right() <= 64 && dirty.bottom() <= 64);
    assert_ne!(target.get(2, 2), base.get(2, 2));
    assert_eq!(target.get(63, 63), base.get(63, 63));

    // Coordonnées invalides ou très lointaines : aucun effet.
    for bad in [
        sample(f32::NAN, 10.0),
        sample(10.0, f32::INFINITY),
        sample(1.0e9, 1.0e9),
        sample(-5000.0, -5000.0),
    ] {
        let mut target = base.clone();
        let mut stroke = RetouchStroke::new(64, 64, s.clone(), Rgba8::WHITE, None);
        assert!(stroke.begin(bad, &base, &mut target).is_empty());
        assert!(stroke.update(bad, &base, &mut target).is_empty());
        assert!(stroke.finish(&base, &mut target).is_empty());
        assert_eq!(target, base);
    }

    // Second begin ignoré après démarrage.
    let mut target = base.clone();
    let mut stroke = RetouchStroke::new(64, 64, s, Rgba8::WHITE, None);
    assert!(!stroke
        .begin(sample(32.0, 32.0), &base, &mut target)
        .is_empty());
    assert!(stroke
        .begin(sample(10.0, 10.0), &base, &mut target)
        .is_empty());
    assert_eq!(stroke.dabs(), 1);
}

#[test]
fn aucun_effet_hors_du_rayon_pour_chaque_outil() {
    let base = textured_base(64, 64);
    // Deux points pour donner une direction au trait (étalement et
    // déformation utilisent le mouvement).
    let points = [sample(32.0, 32.0), sample(36.0, 32.0)];
    for kind in ALL_KINDS {
        let mut s = settings(kind);
        s.size = 12.0;
        let (target, dirty) = apply(&base, s, &points, None);
        assert!(!dirty.is_empty(), "effet attendu {:?}", kind);
        // Coins opposés très loin du rayon de 6 px.
        assert_eq!(target.get(2, 2), base.get(2, 2), "hors rayon {:?}", kind);
        assert_eq!(
            target.get(61, 61),
            base.get(61, 61),
            "hors rayon {:?}",
            kind
        );
        assert!(dirty.x >= 0 && dirty.y >= 0);
        assert!(dirty.right() <= 64 && dirty.bottom() <= 64);
        // Le rectangle sale englobe la dernière touche modifiée.
        assert!(dirty.contains(36, 32), "touche sale {:?}", kind);
    }
}

#[test]
fn cadre_pointeur_et_couverture_maximale_sans_double_effet() {
    let base = textured_base(80, 80);
    // Même tracé géométrique échantillonné avec une cadence différente :
    // le pas de stamp fixe doit produire exactement les mêmes touches.
    let direct = [sample(20.0, 40.0), sample(60.0, 40.0)];
    let subdivise = [
        sample(20.0, 40.0),
        sample(27.0, 40.0),
        sample(40.0, 40.0),
        sample(53.0, 40.0),
        sample(60.0, 40.0),
    ];
    for kind in ALL_KINDS {
        let mut s = settings(kind);
        s.size = 12.0;
        s.spacing = 0.25;
        s.hardness = 0.6;
        let (direct_target, direct_dirty) = apply(&base, s.clone(), &direct, None);
        let (sub_target, sub_dirty) = apply(&base, s, &subdivise, None);
        assert_eq!(direct_target, sub_target, "cadence {:?}", kind);
        assert_eq!(direct_dirty, sub_dirty, "dirty cadence {:?}", kind);
    }

    // Un aller-retour sur le même segment ne renforce pas l'effet : les
    // brosses sans mémoire, le clone et la réparation sont en couverture max.
    let one_pass = [sample(20.0, 40.0), sample(40.0, 40.0)];
    let round_trip = [
        sample(20.0, 40.0),
        sample(40.0, 40.0),
        sample(20.0, 40.0),
        sample(40.0, 40.0),
    ];
    for kind in [
        RetouchKind::Clone,
        RetouchKind::Repair,
        RetouchKind::Dodge,
        RetouchKind::Burn,
        RetouchKind::Sharpen,
        RetouchKind::Soften,
        RetouchKind::Saturate,
    ] {
        let mut s = settings(kind);
        s.size = 12.0;
        s.spacing = 0.25;
        s.hardness = 0.6;
        let (once, _) = apply(&base, s.clone(), &one_pass, None);
        let (twice, _) = apply(&base, s, &round_trip, None);
        assert_eq!(once, twice, "pas de double effet {:?}", kind);
    }
}

#[test]
fn clone_met_a_jour_couleur_et_alpha_sur_destination_transparente() {
    let base = TileGrid::from_fn(64, 64, |x, y| {
        if x < 20 {
            Rgba8::TRANSPARENT
        } else {
            Rgba8::new((160 + x) as u8, (40 + y) as u8, 30, 180)
        }
    });
    let snapshot = base.clone();
    let mut s = settings(RetouchKind::Clone);
    s.size = 12.0;
    s.hardness = 1.0;
    let (target, dirty) = single_dab(&base, s, 8.5, 32.5);
    assert_eq!(base, snapshot);
    assert!(!dirty.is_empty());
    let source = base.get(20, 32);
    assert_eq!(source.a, 180);
    // Centre plein : la destination transparente reçoit couleur et alpha source.
    assert_eq!(target.get(8, 32), source);

    // Couverture partielle : la source est atténuée en alpha, couleur droite
    // conservée (pas de halo noir prémultiplié).
    let mut edge_settings = settings(RetouchKind::Clone);
    edge_settings.size = 12.0;
    edge_settings.hardness = 0.0;
    let (edge_target, _) = single_dab(&base, edge_settings, 8.5, 32.5);
    let edge = edge_target.get(13, 32);
    let edge_source = base.get(25, 32);
    assert!(
        edge.a > 0 && edge.a < 180,
        "alpha partiel attendu : {edge:?}"
    );
    assert!(
        (edge.r as i16 - edge_source.r as i16).abs() <= 2
            && (edge.g as i16 - edge_source.g as i16).abs() <= 2
            && (edge.b as i16 - edge_source.b as i16).abs() <= 2,
        "couleur droite attendue : {edge:?} vs {edge_source:?}"
    );
}

#[test]
fn repair_deterministe_rogne_par_la_selection_et_alpha_preserve() {
    let base = TileGrid::from_fn(64, 64, |x, y| {
        let dx = x as i32 - 32;
        let dy = y as i32 - 32;
        if (-3..=3).contains(&dx) && (-3..=3).contains(&dy) {
            Rgba8::new(250, 10, 10, 200)
        } else {
            Rgba8::new(0, 0, 255, 200)
        }
    });
    let selection = Arc::new(TileGrid::from_fn(64, 64, |x, _| {
        if x < 32 {
            Rgba8::new(255, 0, 0, 255)
        } else {
            Rgba8::TRANSPARENT
        }
    }));
    let mut s = settings(RetouchKind::Repair);
    s.size = 14.0;
    let run = || {
        apply(
            &base,
            s.clone(),
            &[sample(32.5, 32.5)],
            Some(selection.clone()),
        )
    };
    let (first, first_dirty) = run();
    let (second, second_dirty) = run();
    assert_eq!(first, second);
    assert_eq!(first_dirty, second_dirty);
    assert!(!first_dirty.is_empty());
    assert!(first_dirty.right() <= 32);
    // Partie sélectionnée réparée, partie hors sélection intacte.
    assert_eq!(first.get(30, 32), Rgba8::new(0, 0, 255, 200));
    assert_eq!(first.get(33, 32), base.get(33, 32));
    assert_eq!(first.get(30, 32).a, 200);
    assert_eq!(first.get(0, 0), base.get(0, 0));
}

#[test]
fn brosses_formules_lineaires_et_masques_tonaux() {
    // Saturation au centre : facteur 1 + strength autour de Y linéaire.
    let color = Rgba8::new(180, 140, 120, 200);
    let base = TileGrid::from_fn(64, 64, |_, _| color);
    let (target, _) = single_dab(&base, settings(RetouchKind::Saturate), 32.5, 32.5);
    let linear = [
        srgb_u8_to_linear(color.r),
        srgb_u8_to_linear(color.g),
        srgb_u8_to_linear(color.b),
    ];
    let y = 0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2];
    let factor = 2.0;
    let expected = Rgba8::new(
        linear_to_srgb_u8(y + (linear[0] - y) * factor),
        linear_to_srgb_u8(y + (linear[1] - y) * factor),
        linear_to_srgb_u8(y + (linear[2] - y) * factor),
        200,
    );
    assert_eq!(target.get(32, 32), expected);
    assert_eq!(target.get(32, 32).a, 200);

    // Exposition : ±2 EV au maximum, masque tonal quadratique linéaire.
    let gray = Rgba8::new(128, 128, 128, 210);
    let gray_base = TileGrid::from_fn(64, 64, |_, _| gray);
    let linear_gray = srgb_u8_to_linear(128);
    let mid_mask = 4.0 * linear_gray * (1.0 - linear_gray);
    let ev = 2.0 * mid_mask;
    let expected_dodge = Rgba8::new(
        linear_to_srgb_u8((linear_gray * 2.0f32.powf(ev)).min(1.0)),
        linear_to_srgb_u8((linear_gray * 2.0f32.powf(ev)).min(1.0)),
        linear_to_srgb_u8((linear_gray * 2.0f32.powf(ev)).min(1.0)),
        210,
    );
    let (dodged, _) = single_dab(&gray_base, settings(RetouchKind::Dodge), 32.5, 32.5);
    assert_eq!(dodged.get(32, 32), expected_dodge);
    let (burned, _) = single_dab(&gray_base, settings(RetouchKind::Burn), 32.5, 32.5);
    assert!(luma(burned.get(32, 32)) < luma(gray));
    assert_eq!(burned.get(32, 32).a, 210);

    // Alpha partiel strictement conservé par les brosses photométriques.
    let translucent = TileGrid::from_fn(64, 64, |x, y| {
        Rgba8::new((60 + x * 2) as u8, (100 + y) as u8, (140 + x) as u8, 173)
    });
    for kind in [
        RetouchKind::Dodge,
        RetouchKind::Burn,
        RetouchKind::Sharpen,
        RetouchKind::Soften,
        RetouchKind::Saturate,
    ] {
        let (target, _) = single_dab(&translucent, settings(kind), 32.5, 32.5);
        for y in 24..40 {
            for x in 24..40 {
                assert_eq!(target.get(x, y).a, 173, "alpha {:?}", kind);
            }
        }
    }
}

#[test]
fn smudge_tampon_porte_alpha_et_couleur_avant_plan() {
    let transparent = TileGrid::new(48, 48);
    // finger = false sur calque transparent : reste transparent (no-op).
    let mut s = settings(RetouchKind::Smudge);
    s.size = 10.0;
    s.finger = false;
    let points = [sample(10.0, 24.0), sample(30.0, 24.0)];
    let (target, dirty) = apply_with_color(
        &transparent,
        s.clone(),
        Rgba8::new(255, 0, 0, 255),
        &points,
        None,
    );
    assert_eq!(target, transparent);
    assert!(dirty.is_empty());

    // finger = true dépose la couleur d'avant-plan, y compris sur transparent.
    let mut finger = s.clone();
    finger.finger = true;
    let (painted, dirty) = apply_with_color(
        &transparent,
        finger,
        Rgba8::new(255, 0, 0, 255),
        &[sample(12.0, 24.0)],
        None,
    );
    assert!(!dirty.is_empty());
    let center = painted.get(12, 24);
    assert!(center.a > 0, "alpha peint attendu : {center:?}");
    assert!(
        center.r > center.g && center.r > center.b,
        "couleur avant-plan rouge attendue : {center:?}"
    );

    // finger = false étale aussi l'alpha du calque courant vers le transparent.
    let band = TileGrid::from_fn(64, 64, |x, _| {
        if x < 32 {
            Rgba8::new(220, 30, 30, 255)
        } else {
            Rgba8::TRANSPARENT
        }
    });
    let mut s = settings(RetouchKind::Smudge);
    s.size = 10.0;
    s.spacing = 0.25;
    let (target, _) = apply(&band, s, &[sample(26.0, 32.0), sample(38.0, 32.0)], None);
    let spread = target.get(36, 32);
    assert!(spread.a > 0, "alpha étalé attendu : {spread:?}");
    assert!(spread.r > spread.g, "rouge étalé attendu : {spread:?}");
}

#[test]
fn warp_champ_accumule_applique_une_fois_en_fin_de_trait() {
    let base = textured_base(64, 64);
    let mut s = settings(RetouchKind::Warp);
    s.size = 16.0;
    s.spacing = 0.25;
    s.warp_mode = "Pousser".to_string();
    let mut target = base.clone();
    let mut stroke = RetouchStroke::new(64, 64, s.clone(), Rgba8::WHITE, None);
    // Aucune écriture intermédiaire pendant le geste.
    assert!(stroke
        .begin(sample(20.0, 32.0), &base, &mut target)
        .is_empty());
    assert!(stroke
        .update(sample(32.0, 32.0), &base, &mut target)
        .is_empty());
    assert!(stroke
        .update(sample(44.0, 32.0), &base, &mut target)
        .is_empty());
    assert_eq!(target, base);
    let dirty = stroke.finish(&base, &mut target);
    assert!(!dirty.is_empty());
    assert_ne!(target, base);
    let snapshot = target.clone();
    assert!(stroke.finish(&base, &mut target).is_empty());
    assert_eq!(target, snapshot);

    // Pousser/Tirer sans déplacement (tap) sont des no-op exacts ;
    // Contracter/Expanser/Tourner agissent dès un stamp unique.
    for mode in ["Pousser", "Tirer"] {
        let mut tap = settings(RetouchKind::Warp);
        tap.size = 16.0;
        tap.warp_mode = mode.to_string();
        let (target, dirty) = single_dab(&base, tap, 32.5, 32.5);
        assert_eq!(target, base, "tap {:?}", mode);
        assert!(dirty.is_empty(), "tap {:?}", mode);
    }
    for mode in ["Contracter", "Expanser", "Tourner"] {
        let mut tap = settings(RetouchKind::Warp);
        tap.size = 16.0;
        tap.warp_mode = mode.to_string();
        let (target, dirty) = single_dab(&base, tap, 32.5, 32.5);
        assert_ne!(target, base, "tap {:?}", mode);
        assert!(!dirty.is_empty(), "tap {:?}", mode);
    }

    // Le warp rééchantillonne l'alpha en prémultiplié : un centre opaque
    // reste opaque hors bord du document.
    let opaque = textured_base(64, 64);
    let mut drag = settings(RetouchKind::Warp);
    drag.size = 16.0;
    drag.spacing = 0.25;
    drag.warp_mode = "Tourner".to_string();
    let (warped, _) = apply(
        &opaque,
        drag,
        &[sample(24.0, 32.0), sample(40.0, 32.0)],
        None,
    );
    assert_eq!(warped.get(32, 32).a, 255);
    assert_eq!(warped.get(28, 28).a, 255);
    assert_eq!(warped.get(0, 0), opaque.get(0, 0));
}

#[test]
fn selection_limite_chaque_outil_et_bornes() {
    let base = textured_base(64, 64);
    let selection = Arc::new(TileGrid::from_fn(64, 64, |x, _| {
        if x < 32 {
            Rgba8::new(255, 0, 0, 255)
        } else {
            Rgba8::TRANSPARENT
        }
    }));
    let points = [sample(24.0, 32.0), sample(30.0, 32.0)];
    for kind in ALL_KINDS {
        let mut s = settings(kind);
        s.size = 12.0;
        s.spacing = 0.25;
        s.hardness = 0.6;
        let (target, dirty) = apply(&base, s, &points, Some(selection.clone()));
        assert!(!dirty.is_empty(), "effet sélectionné {:?}", kind);
        assert!(dirty.right() <= 32, "rognage sélection {:?}", kind);
        for y in 0..64 {
            for x in 32..64 {
                assert_eq!(target.get(x, y), base.get(x, y), "{:?} ({x},{y})", kind);
            }
        }
        assert_ne!(target, base, "effet attendu {:?}", kind);
    }

    // Déclenchements aux bords et hors canevas : jamais de panique, jamais
    // d'effet hors document.
    for kind in ALL_KINDS {
        let mut s = settings(kind);
        s.size = 16.0;
        for position in [
            sample(-2.0, -3.0),
            sample(65.0, 65.0),
            sample(0.0, 32.0),
            sample(63.0, 63.0),
        ] {
            let (target, dirty) = single_dab(&base, s.clone(), position.x, position.y);
            assert!(dirty.x >= 0 && dirty.y >= 0, "{:?}", kind);
            assert!(dirty.right() <= 64 && dirty.bottom() <= 64, "{:?}", kind);
            assert_eq!(target.width(), 64);
            assert_eq!(target.height(), 64);
        }
    }
}
