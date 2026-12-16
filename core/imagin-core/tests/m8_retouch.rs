use std::sync::Arc;

use imagin_core::paint::PointerSample;
use imagin_core::retouch::{CloneSource, RetouchKind, RetouchSettings, RetouchStroke};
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

#[test]
fn clone_source_utilisateur_et_semantique_aligned() {
    // Mire où chaque pixel encode ses coordonnées.
    let base = TileGrid::from_fn(96, 96, |x, y| {
        Rgba8::new((x * 2) as u8, (y * 2) as u8, ((x + y) % 256) as u8, 255)
    });
    let snapshot = base.clone();

    // Source explicite par décalage : destination → source = (+10, -5).
    let mut s = settings(RetouchKind::Clone);
    s.size = 4.0;
    s.hardness = 1.0;
    s.aligned = true;
    let mut target = base.clone();
    let mut stroke =
        RetouchStroke::new(96, 96, s.clone(), Rgba8::WHITE, None).with_clone_source_delta(10, -5);
    let dirty = stroke.begin(sample(30.5, 30.5), &base, &mut target);
    let dirty = dirty.union(&stroke.finish(&base, &mut target));
    assert!(!dirty.is_empty());
    assert_eq!(stroke.clone_delta(), Some((10, -5)));
    assert_eq!(target.get(30, 30), base.get(40, 25));
    assert_eq!(target.get(0, 0), base.get(0, 0));

    // Source par point : le décalage est figé au premier appui du geste.
    let mut s = settings(RetouchKind::Clone);
    s.size = 6.0;
    s.hardness = 1.0;
    s.spacing = 1.0;
    s.aligned = true;
    let mut target = base.clone();
    let mut stroke = RetouchStroke::new(96, 96, s.clone(), Rgba8::WHITE, None)
        .with_clone_source_point(70.5, 20.5);
    let dirty = stroke.begin(sample(20.5, 20.5), &base, &mut target);
    let dirty = dirty.union(&stroke.update(sample(30.5, 20.5), &base, &mut target));
    let dirty = dirty.union(&stroke.finish(&base, &mut target));
    assert!(!dirty.is_empty());
    assert_eq!(stroke.clone_delta(), Some((50, 0)));
    // Le vecteur reste constant pendant le trait : à x=30 la source est x=80.
    assert_eq!(target.get(30, 20), base.get(80, 20));
    assert_eq!(target.get(5, 5), base.get(5, 5));

    // Même instance, nouveau geste : aligned=true conserve le vecteur (50, 0).
    let second = stroke.begin(sample(40.5, 40.5), &base, &mut target);
    assert!(!second.is_empty());
    let second_finish = stroke.finish(&base, &mut target);
    assert_eq!(second.union(&second_finish), second);
    assert_eq!(stroke.clone_delta(), Some((50, 0)));
    assert_eq!(target.get(40, 40), base.get(90, 40));

    // aligned=false : le vecteur est ré-ancré à chaque nouveau geste.
    let mut s = settings(RetouchKind::Clone);
    s.size = 6.0;
    s.hardness = 1.0;
    s.aligned = false;
    let mut target = base.clone();
    let mut stroke =
        RetouchStroke::new(96, 96, s, Rgba8::WHITE, None).with_clone_source_point(70.5, 20.5);
    assert!(!stroke
        .begin(sample(20.5, 20.5), &base, &mut target)
        .is_empty());
    assert_eq!(stroke.clone_delta(), Some((50, 0)));
    let _ = stroke.finish(&base, &mut target);
    assert_eq!(stroke.clone_delta(), None, "aligned=false ré-ancrera");
    assert_eq!(target.get(20, 20), base.get(70, 20));
    assert!(!stroke
        .begin(sample(40.5, 40.5), &base, &mut target)
        .is_empty());
    // Ré-ancrage : source = point source absolu (70, 20).
    assert_eq!(stroke.clone_delta(), Some((30, -20)));
    let _ = stroke.finish(&base, &mut target);
    assert_eq!(target.get(40, 40), base.get(70, 20));

    // Source hors document : aucun effet, aucune panique.
    let mut s = settings(RetouchKind::Clone);
    s.size = 8.0;
    let mut target = base.clone();
    let mut stroke = RetouchStroke::new(96, 96, s, Rgba8::WHITE, None)
        .with_clone_source(CloneSource::Point((-500.0, -500.0)));
    let dirty = stroke.begin(sample(32.5, 32.5), &base, &mut target);
    let dirty = dirty.union(&stroke.finish(&base, &mut target));
    assert!(dirty.is_empty());
    assert_eq!(target, base);
    assert_eq!(base, snapshot);
}

#[test]
fn clone_et_reparation_sample_all_lisent_le_composite_sans_le_modifier() {
    let active = TileGrid::from_fn(64, 64, |_, _| Rgba8::new(30, 40, 50, 255));
    let composite = TileGrid::from_fn(64, 64, |x, y| {
        Rgba8::new(180, (60 + x * 2) as u8, (90 + y) as u8, 255)
    });
    let composite_snapshot = composite.clone();
    let composite = Arc::new(composite);

    // Clone avec sample_all=true lit le composite dans le calque actif.
    let mut s = settings(RetouchKind::Clone);
    s.size = 4.0;
    s.hardness = 1.0;
    s.aligned = true;
    s.sample_all = true;
    let mut target = active.clone();
    let mut stroke = RetouchStroke::new(64, 64, s.clone(), Rgba8::WHITE, None)
        .with_sample_source(composite.clone())
        .with_clone_source_delta(8, 0);
    let dirty = stroke.begin(sample(32.5, 32.5), &active, &mut target);
    let dirty = dirty.union(&stroke.finish(&active, &mut target));
    assert!(!dirty.is_empty());
    assert_eq!(
        target.get(32, 32),
        composite.get(40, 32),
        "le clone doit échantillonner le composite visible"
    );
    assert_eq!(*composite, composite_snapshot, "composite en lecture seule");

    // sample_all=false lit toujours le calque actif seul.
    let mut solo = s.clone();
    solo.sample_all = false;
    let mut solo_target = active.clone();
    let mut solo_stroke = RetouchStroke::new(64, 64, solo, Rgba8::WHITE, None)
        .with_sample_source(composite.clone())
        .with_clone_source_delta(8, 0);
    let _ = solo_stroke.begin(sample(32.5, 32.5), &active, &mut solo_target);
    let _ = solo_stroke.finish(&active, &mut solo_target);
    assert_eq!(solo_target.get(32, 32), active.get(40, 32));

    // Réparation sample_all=true : le calque actif rouge est réparé avec le
    // fond bleu du composite, sans écriture dans le composite.
    let active_red = TileGrid::from_fn(64, 64, |x, y| {
        if (-4..=4).contains(&(x as i32 - 32)) && (-4..=4).contains(&(y as i32 - 32)) {
            Rgba8::new(240, 20, 20, 255)
        } else {
            Rgba8::new(120, 60, 30, 255)
        }
    });
    let composite_blue = Arc::new(TileGrid::from_fn(64, 64, |_, _| {
        Rgba8::new(20, 60, 200, 255)
    }));
    let blue_snapshot = (*composite_blue).clone();
    let mut repair = settings(RetouchKind::Repair);
    repair.size = 16.0;
    repair.sample_all = true;
    let mut repaired = active_red.clone();
    let mut stroke = RetouchStroke::new(64, 64, repair.clone(), Rgba8::WHITE, None)
        .with_sample_source(composite_blue.clone());
    let dirty = stroke.begin(sample(32.5, 32.5), &active_red, &mut repaired);
    let dirty = dirty.union(&stroke.finish(&active_red, &mut repaired));
    assert!(!dirty.is_empty());
    let center = repaired.get(32, 32);
    assert_eq!(center.a, 255);
    assert!(
        center.b > center.r && center.b > cmax(center.r, center.g),
        "le fond bleu du composite doit remplacer l'objet rouge : {center:?}"
    );
    assert_eq!(*composite_blue, blue_snapshot, "composite en lecture seule");

    // Sans sample_all, la réparation reste sur le calque actif (rouge/brun).
    repair.sample_all = false;
    let mut local_target = active_red.clone();
    let mut stroke =
        RetouchStroke::new(64, 64, repair, Rgba8::WHITE, None).with_sample_source(composite_blue);
    let _ = stroke.begin(sample(32.5, 32.5), &active_red, &mut local_target);
    let _ = stroke.finish(&active_red, &mut local_target);
    let local_center = local_target.get(32, 32);
    assert!(
        local_center.r > local_center.b,
        "sans sample_all le calque actif reste la source : {local_center:?}"
    );
}

fn cmax(a: u8, b: u8) -> u8 {
    a.max(b)
}

#[test]
fn reparation_patchmatch_sur_degrade_sans_residu_ni_couture() {
    let background = |x: u32, y: u32| -> Rgba8 {
        let value = (40 + (x * 160) / 95).min(220) as u8;
        let tint = (90 + (y * 60) / 95).min(210) as u8;
        Rgba8::new(value, tint, 120, 190)
    };
    let base = TileGrid::from_fn(96, 96, |x, y| {
        if (42..=54).contains(&x) && (42..=54).contains(&y) {
            Rgba8::new(250, 5, 5, 190)
        } else {
            background(x, y)
        }
    });
    let snapshot = base.clone();
    let mut s = settings(RetouchKind::Repair);
    s.size = 24.0;
    s.repair_mode = "Réparation".to_string();
    let points = [sample(48.5, 48.5)];
    let (first, dirty) = apply(&base, s.clone(), &points, None);
    let (second, dirty_second) = apply(&base, s, &points, None);
    assert_eq!(first, second, "déterminisme strict de la réparation");
    assert_eq!(dirty, dirty_second);
    assert!(!dirty.is_empty());
    assert_eq!(base, snapshot, "base immuable");

    // Aucun résidu rouge au centre, alpha de destination conservé.
    let center = first.get(48, 48);
    assert_ne!(center, base.get(48, 48));
    assert_eq!(center.a, 190);
    assert!(
        center.g > center.r.saturating_sub(20) || center.r < 200,
        "résidu de l'objet rouge : {center:?}"
    );
    assert!(
        center.r < 200,
        "le rouge de l'objet ne doit pas rester : {center:?}"
    );
    // Continuité avec la zone réparée (écart borné par rapport au fond).
    let neighbor = first.get(48, 62);
    assert!(
        (center.r as i32 - neighbor.r as i32).abs() <= 40,
        "{center:?} vs {neighbor:?}"
    );
    // Pixels hors de l'empreinte strictement inchangés.
    for y in 0..96 {
        for x in 0..96 {
            let dx = x - 48;
            let dy = y - 48;
            if dx * dx + dy * dy > 14 * 14 {
                assert_eq!(first.get(x, y), base.get(x, y), "hors masque ({x},{y})");
            }
        }
    }
}

#[test]
fn reparation_modes_objet_et_correcteur() {
    // Mode Objet : anneau homogène (128) près du masque et fond lointain très
    // légèrement différent (132) dans la bordure, hors de la ROI étroite du
    // mode Réparation mais dans la ROI élargie du mode Objet.
    let background = Rgba8::new(128, 128, 128, 255);
    let far = Rgba8::new(132, 132, 132, 255);
    let base = TileGrid::from_fn(128, 128, |x, y| {
        let dx = x as i32 - 64;
        let dy = y as i32 - 64;
        if (-2..=2).contains(&dx) && (-2..=2).contains(&dy) {
            Rgba8::new(240, 10, 10, 255)
        } else if x < 26 || y < 26 || x > 103 || y > 103 {
            far
        } else {
            background
        }
    });
    let mut standard = settings(RetouchKind::Repair);
    standard.size = 14.0;
    standard.repair_mode = "Réparation".to_string();
    let (repaired_std, _) = apply(&base, standard, &[sample(64.5, 64.5)], None);
    let center_std = repaired_std.get(64, 64);
    assert_eq!(center_std.a, 255);
    assert!(
        center_std.r.abs_diff(128) <= 2,
        "Réparation puise dans le contexte proche : {center_std:?}"
    );

    let mut object = settings(RetouchKind::Repair);
    object.size = 14.0;
    object.repair_mode = "Objet".to_string();
    let (repaired_obj, dirty_obj) = apply(&base, object, &[sample(64.5, 64.5)], None);
    assert!(!dirty_obj.is_empty());
    let center_obj = repaired_obj.get(64, 64);
    assert_eq!(center_obj.a, 255);
    assert_ne!(
        center_obj, center_std,
        "Objet privilégie le fond lointain (ROI élargie + pénalité de distance)"
    );
    assert!(
        center_obj.r > center_std.r,
        "Objet doit se rapprocher du fond lointain plus clair : {center_obj:?} vs {center_std:?}"
    );

    // Mode Correcteur : objet magenta sur dégradé gris ; le raccord
    // colorimétrique au bord doit rester neutre et proche en luminance.
    let gray_base = TileGrid::from_fn(96, 96, |x, _| {
        let value = (70 + (x * 110) / 95).min(180) as u8;
        Rgba8::new(value, value, value, 255)
    });
    let with_object = TileGrid::from_fn(96, 96, |x, y| {
        if (42..=54).contains(&x) && (42..=54).contains(&y) {
            Rgba8::new(240, 10, 220, 255)
        } else {
            gray_base.get(x as i32, y as i32)
        }
    });
    let mut heal = settings(RetouchKind::Repair);
    heal.size = 26.0;
    heal.repair_mode = "Correcteur".to_string();
    let (healed, dirty_heal) = apply(&with_object, heal, &[sample(48.5, 48.5)], None);
    assert!(!dirty_heal.is_empty());
    let healed_center = healed.get(48, 48);
    assert_eq!(healed_center.a, 255);
    assert!(
        (healed_center.r as i32 - healed_center.g as i32).abs() <= 12
            && (healed_center.g as i32 - healed_center.b as i32).abs() <= 12,
        "pas de teinte parasite magenta : {healed_center:?}"
    );
    let expected = gray_base.get(48, 48);
    assert!(
        (healed_center.r as i32 - expected.r as i32).abs() <= 25,
        "luminance raccordée au fond : {healed_center:?} vs {expected:?}"
    );
    // Le bord hors masque reste intact.
    assert_eq!(healed.get(30, 48), with_object.get(30, 48));
}

#[test]
fn reparation_sans_candidat_conserve_les_pixels_et_garde_16mp() {
    // Masque couvrant toute l'image : aucun patch source valide → entrée exacte.
    let full = TileGrid::from_fn(8, 8, |x, y| {
        Rgba8::new((x * 30) as u8, (y * 30) as u8, 100, 255)
    });
    let mut s = settings(RetouchKind::Repair);
    s.size = 20.0;
    s.hardness = 1.0;
    let (target, dirty) = apply(&full, s.clone(), &[sample(4.0, 4.0)], None);
    assert_eq!(target, full, "aucun candidat = pixels inchangés");
    assert!(dirty.is_empty());

    // Calque transparent : aucun pixel source ne porte de couleur preuve.
    let transparent = TileGrid::new(32, 32);
    let (target, dirty) = apply(&transparent, s, &[sample(16.0, 16.0)], None);
    assert_eq!(target, transparent);
    assert!(dirty.is_empty());
    assert_eq!(transparent.get(16, 16), Rgba8::TRANSPARENT);

    // Très grande zone (ROI > 16 MP) : refus sans mutation, indicateur levé.
    let width = 4100u32;
    let height = 4100u32;
    let huge = TileGrid::new(width, height);
    let mut target = huge.clone();
    let mut guard = settings(RetouchKind::Repair);
    guard.size = 300.0;
    guard.hardness = 1.0;
    guard.spacing = 0.25;
    let mut stroke = RetouchStroke::new(width, height, guard, Rgba8::WHITE, None);
    let dirty = stroke.begin(sample(20.0, 20.0), &huge, &mut target);
    let dirty = dirty.union(&stroke.update(sample(4000.0, 4000.0), &huge, &mut target));
    let dirty = dirty.union(&stroke.finish(&huge, &mut target));
    assert!(stroke.repair_skipped(), "garde 16 MP attendue");
    assert!(dirty.is_empty());
    assert_eq!(target, huge);
}

#[test]
fn pression_et_plages_tonales_complementaires() {
    // Brûlage : Ombres assombrit préférentiellement les ombres.
    let base = TileGrid::from_fn(64, 64, |x, _| {
        let value = if x < 21 {
            30
        } else if x < 43 {
            128
        } else {
            220
        };
        Rgba8::new(value, value, value, 200)
    });
    let dark = base.get(10, 32);
    let bright = base.get(54, 32);
    let mut s = settings(RetouchKind::Burn);
    s.size = 56.0;
    s.range = "Ombres".to_string();
    let (target, _) = single_dab(&base, s, 32.5, 32.5);
    let dark_delta = luma(dark) - luma(target.get(10, 32));
    let bright_delta = luma(bright) - luma(target.get(54, 32));
    assert!(dark_delta > 0.0 && dark_delta > bright_delta);
    assert_eq!(target.get(10, 32).a, 200);

    // Pression : réduit la taille et l'effet du clone.
    let source = TileGrid::from_fn(64, 64, |x, y| {
        Rgba8::new((x * 3) as u8, (y * 3) as u8, 77, 255)
    });
    let mut clone = settings(RetouchKind::Clone);
    clone.size = 20.0;
    clone.hardness = 1.0;
    clone.pressure_sensitivity = 1.0;
    clone.aligned = true;
    let mut high = sample(32.0, 32.0);
    high.pressure = 1.0;
    let mut low = sample(32.0, 32.0);
    low.pressure = 0.25;
    let (high_target, _) = apply(&source, clone.clone(), &[high], None);
    let (low_target, _) = apply(&source, clone, &[low], None);
    assert_ne!(high_target.get(32, 32), source.get(32, 32));
    // À 7 px du centre, la pression forte clone encore, la faible non.
    assert_ne!(high_target.get(39, 32), source.get(39, 32));
    assert_eq!(low_target.get(39, 32), source.get(39, 32));
}

fn slow_path_points() -> Vec<PointerSample> {
    let mut points = Vec::new();
    for index in 0..180 {
        let t = index as f32;
        points.push(PointerSample {
            x: 240.0 + t * 0.14,
            y: 48.0 + (t * 0.05).sin() * 2.0,
            pressure: if index % 3 == 0 { 0.7 } else { 1.0 },
            tilt_x: 0.0,
            tilt_y: 0.0,
        });
    }
    points
}

fn sparse_base() -> TileGrid {
    // Tuile 0 opaque et texturée, tuile 1 entièrement transparente (absente).
    TileGrid::from_fn(320, 96, |x, y| {
        if x < 256 {
            let v = (x * 37 + y * 91 + x * y * 13) % 256;
            Rgba8::rgb(
                v as u8,
                ((v * 3 + x * 17) % 256) as u8,
                ((v * 7 + y * 23) % 256) as u8,
            )
        } else {
            Rgba8::TRANSPARENT
        }
    })
}

#[test]
fn apercu_vivant_retouche_resultat_final_identique_sans_tuiles_vides() {
    let base = sparse_base();
    let points = slow_path_points();
    let kinds = [
        RetouchKind::Dodge,
        RetouchKind::Burn,
        RetouchKind::Saturate,
        RetouchKind::Sharpen,
        RetouchKind::Soften,
        RetouchKind::Clone,
        RetouchKind::Smudge,
    ];
    for kind in kinds {
        let mut s = settings(kind);
        s.size = 14.0;
        s.hardness = 0.6;
        s.strength = 0.75;
        s.exposure = 0.65;
        s.spacing = 0.25;
        s.smoothing = 0.12;
        s.pressure_sensitivity = 0.4;
        if kind == RetouchKind::Smudge {
            s.finger = true;
        }
        let make = |live: bool| {
            let mut target = base.clone();
            let mut stroke = RetouchStroke::new(320, 96, s.clone(), Rgba8::rgb(40, 180, 220), None)
                .with_live_preview(live);
            if kind == RetouchKind::Clone {
                stroke = stroke.with_clone_source_delta(-16, 3);
            }
            let mut dirty = stroke.begin(points[0], &base, &mut target);
            for point in &points[1..] {
                dirty = dirty.union(&stroke.update(*point, &base, &mut target));
            }
            dirty = dirty.union(&stroke.finish(&base, &mut target));
            (target, stroke.dabs(), dirty)
        };
        let (plain_target, plain_dabs, _) = make(false);
        let (live_target, live_dabs, _) = make(true);
        assert_eq!(live_target, plain_target, "sortie finale ({kind:?})");
        assert_eq!(live_dabs, plain_dabs, "nombre de touches ({kind:?})");
        assert_eq!(
            live_target.tile_count(),
            plain_target.tile_count(),
            "tuiles finales ({kind:?})"
        );
        assert!(live_dabs > 2, "plusieurs touches attendues ({kind:?})");
        for tile_x in 0..2 {
            for tile_y in 0..1 {
                let id = imagin_core::tile::TileId::new(tile_x, tile_y);
                if let Some(tile) = live_target.tile(id) {
                    assert!(!tile.is_empty(), "tuile vide résiduelle ({kind:?})");
                }
            }
        }
        assert_eq!(base, sparse_base(), "base immuable ({kind:?})");
    }
}

#[test]
fn apercu_vivant_retouche_restaure_et_evite_les_tuiles_d_apercu() {
    let base = textured_base(96, 96);
    let kinds = [
        RetouchKind::Dodge,
        RetouchKind::Burn,
        RetouchKind::Saturate,
        RetouchKind::Sharpen,
        RetouchKind::Soften,
        RetouchKind::Clone,
        RetouchKind::Smudge,
    ];
    let tiny = [sample(40.0, 40.0), sample(40.05, 40.05), sample(40.1, 40.1)];
    for kind in kinds {
        let mut s = settings(kind);
        s.size = 12.0;
        s.hardness = 0.6;
        s.strength = 0.7;
        s.exposure = 0.7;
        s.spacing = 0.25;
        s.smoothing = 0.0;
        s.pressure_sensitivity = 0.0;

        let mut plain_target = base.clone();
        let mut plain = RetouchStroke::new(96, 96, s.clone(), Rgba8::WHITE, None);
        plain.begin(tiny[0], &base, &mut plain_target);
        let mut dirty_plain = Rect::empty();
        for point in &tiny[1..] {
            dirty_plain = dirty_plain.union(&plain.update(*point, &base, &mut plain_target));
        }
        assert!(
            dirty_plain.is_empty(),
            "sans aperçu, doit rester vide ({kind:?})"
        );
        assert_eq!(plain.dabs(), 1);

        let mut preview_target = base.clone();
        let mut preview =
            RetouchStroke::new(96, 96, s.clone(), Rgba8::WHITE, None).with_live_preview(true);
        preview.begin(tiny[0], &base, &mut preview_target);
        let mut dirty_preview = Rect::empty();
        for point in &tiny[1..] {
            dirty_preview =
                dirty_preview.union(&preview.update(*point, &base, &mut preview_target));
        }
        assert!(
            !dirty_preview.is_empty(),
            "aperçu vivant non vide attendu ({kind:?})"
        );
        assert_eq!(
            preview.dabs(),
            1,
            "l'aperçu ne compte pas de touche ({kind:?})"
        );
        assert_ne!(
            preview_target, plain_target,
            "la cible doit différer tant que l'aperçu est visible ({kind:?})"
        );

        // Déplacement exactement égal à deux pas (spacing × taille = 3 px ×
        // 2) : l'aperçu est restauré puis deux touches committées sont posées,
        // sans aperçu résiduel. Le résultat coïncide avec le trait sans aperçu.
        let target_point = sample(46.0, 40.0);
        let update_preview = preview.update(target_point, &base, &mut preview_target);
        let update_plain = plain.update(target_point, &base, &mut plain_target);
        assert!(!update_preview.is_empty());
        assert!(!update_plain.is_empty());
        assert_eq!(
            preview.dabs(),
            3,
            "deux touches committées en plus ({kind:?})"
        );
        assert_eq!(plain.dabs(), preview.dabs());
        assert_eq!(
            preview_target, plain_target,
            "restauration exacte avant touche committée ({kind:?})"
        );
        let finish_preview = preview.finish(&base, &mut preview_target);
        let finish_plain = plain.finish(&base, &mut plain_target);
        assert!(finish_preview.is_empty(), "{kind:?}");
        assert!(finish_plain.is_empty(), "{kind:?}");
        assert_eq!(preview_target, plain_target);
    }

    // Tuile d'aperçu créée dans une zone transparente (absente de la base) :
    // elle doit être retirée à la restauration.
    let base = sparse_base();
    let mut s = settings(RetouchKind::Clone);
    s.size = 8.0;
    s.hardness = 1.0;
    s.spacing = 0.25;
    s.smoothing = 0.0;
    s.pressure_sensitivity = 0.0;
    let mut target = base.clone();
    let mut stroke = RetouchStroke::new(320, 96, s, Rgba8::WHITE, None)
        .with_clone_source_delta(-20, 0)
        .with_live_preview(true);
    stroke.begin(sample(252.0, 48.0), &base, &mut target);
    let baseline = target.clone();
    let baseline_tiles = baseline.tile_count();
    // Micro-déplacement : l'aperçu centré à 252.6 déborde dans la tuile 1 absente.
    let dirty = stroke.update(sample(252.6, 48.0), &base, &mut target);
    assert!(!dirty.is_empty());
    assert!(target.tile_count() > baseline_tiles);
    // Retour exact sur la dernière touche : l'aperçu est restauré et retiré.
    let restored = stroke.update(sample(252.0, 48.0), &base, &mut target);
    assert!(!restored.is_empty());
    assert_eq!(target, baseline);
    assert_eq!(target.tile_count(), baseline_tiles);
}

#[test]
fn apercu_vivant_desactive_comportement_inchange() {
    let base = textured_base(96, 96);
    let mut s = settings(RetouchKind::Saturate);
    s.size = 12.0;
    s.hardness = 0.6;
    s.spacing = 0.25;
    s.smoothing = 0.0;
    let points = [sample(40.0, 40.0), sample(40.1, 40.1), sample(52.0, 44.0)];
    let run = |live: bool| {
        let mut target = base.clone();
        let mut stroke =
            RetouchStroke::new(96, 96, s.clone(), Rgba8::WHITE, None).with_live_preview(live);
        let mut rects = Vec::new();
        rects.push(stroke.begin(points[0], &base, &mut target));
        for point in &points[1..] {
            rects.push(stroke.update(*point, &base, &mut target));
        }
        rects.push(stroke.finish(&base, &mut target));
        (target, stroke.dabs(), rects)
    };
    let default_run = run(false);
    let mut target = base.clone();
    let mut stroke = RetouchStroke::new(96, 96, s, Rgba8::WHITE, None);
    let mut manual = Vec::new();
    manual.push(stroke.begin(points[0], &base, &mut target));
    for point in &points[1..] {
        manual.push(stroke.update(*point, &base, &mut target));
    }
    manual.push(stroke.finish(&base, &mut target));
    assert_eq!(default_run.0, target);
    assert_eq!(default_run.1, stroke.dabs());
    assert_eq!(default_run.2, manual);
}

#[test]
fn apercu_vivant_selection_et_clone_sample_all_identiques() {
    let base = textured_base(128, 128);
    let selection = Arc::new(TileGrid::from_fn(128, 128, |x, y| {
        let value = ((x * 3 + y * 5) % 256) as u8;
        Rgba8::new(value, 0, 0, 255)
    }));
    let composite = Arc::new(TileGrid::from_fn(128, 128, |x, y| {
        Rgba8::new(
            ((x * 5 + 40) % 256) as u8,
            ((y * 7 + 80) % 256) as u8,
            ((x + y) * 2 % 256) as u8,
            255,
        )
    }));
    let mut points = Vec::new();
    for index in 0..140 {
        let t = index as f32;
        points.push(PointerSample {
            x: 34.0 + t * 0.17,
            y: 42.0 + (t * 0.04).cos() * 3.0,
            pressure: if index % 4 == 0 { 0.6 } else { 1.0 },
            tilt_x: 0.0,
            tilt_y: 0.0,
        });
    }
    for kind in [
        RetouchKind::Saturate,
        RetouchKind::Clone,
        RetouchKind::Smudge,
    ] {
        let mut s = settings(kind);
        s.size = 16.0;
        s.hardness = 0.5;
        s.strength = 0.8;
        s.exposure = 0.7;
        s.spacing = 0.25;
        s.smoothing = 0.1;
        s.pressure_sensitivity = 0.3;
        s.sample_all = true;
        let run = |live: bool| {
            let mut target = base.clone();
            let mut stroke = RetouchStroke::new(
                128,
                128,
                s.clone(),
                Rgba8::rgb(210, 60, 30),
                Some(selection.clone()),
            )
            .with_sample_source(composite.clone())
            .with_live_preview(live);
            if kind == RetouchKind::Clone {
                stroke = stroke.with_clone_source_delta(18, -7);
            }
            let mut dirty = stroke.begin(points[0], &base, &mut target);
            for point in &points[1..] {
                dirty = dirty.union(&stroke.update(*point, &base, &mut target));
            }
            dirty = dirty.union(&stroke.finish(&base, &mut target));
            (target, stroke.dabs(), dirty)
        };
        let (plain_target, plain_dabs, _) = run(false);
        let (live_target, live_dabs, _) = run(true);
        assert_eq!(live_target, plain_target, "sélection/composite ({kind:?})");
        assert_eq!(live_dabs, plain_dabs, "{kind:?}");
        assert_eq!(live_target.tile_count(), plain_target.tile_count());
    }
}

#[test]
fn apercu_vivant_deformation_et_reparation_inchanges() {
    let base = textured_base(96, 96);
    let points = [
        sample(40.0, 40.0),
        sample(40.15, 40.1),
        sample(44.0, 43.0),
        sample(52.0, 47.0),
    ];
    for kind in [RetouchKind::Warp, RetouchKind::Repair] {
        let mut s = settings(kind);
        s.size = 20.0;
        s.hardness = 0.5;
        s.strength = 0.8;
        s.spacing = 0.25;
        s.smoothing = 0.0;
        s.warp_mode = "Pousser".to_string();
        s.repair_mode = "Réparation".to_string();
        let mut plain_target = base.clone();
        let mut plain = RetouchStroke::new(96, 96, s.clone(), Rgba8::WHITE, None);
        let mut live_target = base.clone();
        let mut live =
            RetouchStroke::new(96, 96, s.clone(), Rgba8::WHITE, None).with_live_preview(true);
        let mut dirty_plain = plain.begin(points[0], &base, &mut plain_target);
        let mut dirty_live = live.begin(points[0], &base, &mut live_target);
        assert_eq!(live_target, base, "cible inchangée au début ({kind:?})");
        for point in &points[1..] {
            dirty_plain = dirty_plain.union(&plain.update(*point, &base, &mut plain_target));
            dirty_live = dirty_live.union(&live.update(*point, &base, &mut live_target));
            // Aucun aperçu n'écrit pour ces deux outils.
            assert_eq!(live_target, plain_target, "{kind:?}");
        }
        dirty_plain = dirty_plain.union(&plain.finish(&base, &mut plain_target));
        dirty_live = dirty_live.union(&live.finish(&base, &mut live_target));
        assert_eq!(live_target, plain_target, "sortie finale ({kind:?})");
        assert_eq!(live.dabs(), plain.dabs(), "touches ({kind:?})");
        assert_eq!(dirty_live, dirty_plain, "rectangles sales ({kind:?})");
        assert_eq!(
            live_target.tile_count(),
            plain_target.tile_count(),
            "tuiles ({kind:?})"
        );
        assert!(!dirty_live.is_empty(), "{kind:?} doit modifier la cible");
    }
}
