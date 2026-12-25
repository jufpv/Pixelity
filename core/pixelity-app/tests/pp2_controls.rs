//! Tests ciblés PP.2 : mise à jour atomique et suppression de contrôles
//! structurés (courbes PSD) sans perdre les contrôles standard.

use pixelity_app::{ControlChoice, ControlNumber, SessionCommand, SessionState};

fn apply(state: &mut SessionState, command: SessionCommand) {
    state.apply(command).expect("commande acceptée");
}

#[test]
fn set_controls_remplace_les_points_de_courbe_et_conserve_le_reste() {
    let mut state = SessionState::seeded();
    apply(
        &mut state,
        SessionCommand::SetNumber {
            owner_id: "adj:curves".into(),
            control_id: "strength".into(),
            value: 0.35,
        },
    );
    apply(
        &mut state,
        SessionCommand::SetControls {
            owner_id: "adj:curves".into(),
            numbers: vec![
                ControlNumber {
                    control_id: "psd.curves.rgb.0.x".into(),
                    value: 0.0,
                },
                ControlNumber {
                    control_id: "psd.curves.rgb.0.y".into(),
                    value: 0.0,
                },
                ControlNumber {
                    control_id: "psd.curves.rgb.1.x".into(),
                    value: 0.5,
                },
                ControlNumber {
                    control_id: "psd.curves.rgb.1.y".into(),
                    value: 0.7,
                },
                ControlNumber {
                    control_id: "psd.curves.rgb.2.x".into(),
                    value: 1.0,
                },
                ControlNumber {
                    control_id: "psd.curves.rgb.2.y".into(),
                    value: 1.0,
                },
            ],
            choices: vec![],
            remove: vec![],
        },
    );

    let snapshot = state.snapshot();
    let controls = &snapshot.controls;
    let number = |id: &str| {
        controls
            .iter()
            .find(|entry| entry.owner_id == "adj:curves" && entry.control_id == id)
            .map(|entry| match &entry.value {
                pixelity_core::ControlValue::Number(value) => *value,
                _ => panic!("valeur numérique attendue pour {id}"),
            })
    };
    assert_eq!(number("strength"), Some(0.35));
    assert_eq!(number("psd.curves.rgb.1.y"), Some(0.7));

    // Suppression du dernier point et déplacement du point médian, en une
    // seule commande : les clés 2.x/2.y disparaissent, strength est conservé.
    apply(
        &mut state,
        SessionCommand::SetControls {
            owner_id: "adj:curves".into(),
            numbers: vec![
                ControlNumber {
                    control_id: "psd.curves.rgb.1.x".into(),
                    value: 0.5,
                },
                ControlNumber {
                    control_id: "psd.curves.rgb.1.y".into(),
                    value: 0.4,
                },
            ],
            choices: vec![],
            remove: vec!["psd.curves.rgb.2.x".into(), "psd.curves.rgb.2.y".into()],
        },
    );
    let snapshot = state.snapshot();
    let controls = &snapshot.controls;
    let number = |id: &str| {
        controls
            .iter()
            .find(|entry| entry.owner_id == "adj:curves" && entry.control_id == id)
            .map(|entry| match &entry.value {
                pixelity_core::ControlValue::Number(value) => *value,
                _ => panic!("valeur numérique attendue pour {id}"),
            })
    };
    assert_eq!(number("strength"), Some(0.35));
    assert_eq!(number("psd.curves.rgb.1.y"), Some(0.4));
    assert_eq!(number("psd.curves.rgb.2.x"), None);
    assert_eq!(number("psd.curves.rgb.2.y"), None);
}

#[test]
fn set_controls_supprime_puis_ecrit_les_numeros_et_choix() {
    let mut state = SessionState::seeded();
    apply(
        &mut state,
        SessionCommand::SetControls {
            owner_id: "adj:levels".into(),
            numbers: vec![ControlNumber {
                control_id: "psd.levels.rgb.inBlack".into(),
                value: 0.1,
            }],
            choices: vec![],
            remove: vec![],
        },
    );
    apply(
        &mut state,
        SessionCommand::SetControls {
            owner_id: "adj:levels".into(),
            numbers: vec![ControlNumber {
                control_id: "psd.levels.rgb.inBlack".into(),
                value: 0.25,
            }],
            choices: vec![ControlChoice {
                control_id: "channel".into(),
                value: "Rouge".into(),
            }],
            // Une suppression ciblée sur la clé réécrite juste après ne doit
            // pas gagner : `remove` s'applique avant `numbers`.
            remove: vec!["psd.levels.rgb.inBlack".into()],
        },
    );
    let snapshot = state.snapshot();
    assert!(snapshot.controls.iter().any(|entry| {
        entry.owner_id == "adj:levels"
            && entry.control_id == "psd.levels.rgb.inBlack"
            && entry.value == pixelity_core::ControlValue::Number(0.25)
    }));
    assert!(snapshot.controls.iter().any(|entry| {
        entry.owner_id == "adj:levels"
            && entry.control_id == "channel"
            && entry.value == pixelity_core::ControlValue::Choice("Rouge".into())
    }));
}
