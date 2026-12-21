//! CLI stdin/stdout minimale exposant `pixelity_app::SessionState` pour rejouer
//! les recettes JSON M9 (`tools/compare/recipe_runner.mjs --session rust`).
//!
//! Protocole ligne à ligne (tabulations) ; une ligne JSON de réponse par
//! commande. Aucune dépendance externe, aucune unsafe.

use std::io::{self, BufRead, Write};

use pixelity_app::{SessionCommand, SessionState};
use pixelity_core::LayerKind;

fn escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn snapshot_json(state: &SessionState, ok: bool, error: Option<&str>) -> String {
    let snap = state.snapshot();
    let err = error
        .map(|e| format!("\"{}\"", escape(e)))
        .unwrap_or_else(|| "null".to_string());
    format!(
        "{{\"ok\":{},\"error\":{},\"has_document\":{},\"layers\":{},\"history\":{},\"history_index\":{},\"can_undo\":{},\"can_redo\":{},\"active_tool\":\"{}\",\"controls\":{}}}",
        ok,
        err,
        snap.document.is_some(),
        snap.layers.len(),
        snap.history.len(),
        snap.history_index,
        snap.can_undo,
        snap.can_redo,
        escape(&snap.active_tool),
        snap.controls.len()
    )
}

fn number(args: &[&str], index: usize, default: f64) -> f32 {
    args.get(index)
        .and_then(|value| value.parse::<f32>().ok())
        .unwrap_or(default as f32)
}

fn main() {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    let mut state = SessionState::seeded();

    for line in stdin.lock().lines() {
        let line = match line {
            Ok(line) => line,
            Err(_) => break,
        };
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.trim().is_empty() {
            continue;
        }
        let parts: Vec<&str> = trimmed.split('\t').collect();
        let op = parts[0].trim().to_ascii_uppercase();
        if op == "QUIT" {
            break;
        }
        if op == "RESET" {
            state = SessionState::seeded();
            let response = snapshot_json(&state, true, None);
            let _ = writeln!(out, "{response}");
            let _ = out.flush();
            continue;
        }
        if op == "SNAPSHOT" {
            let response = snapshot_json(&state, true, None);
            let _ = writeln!(out, "{response}");
            let _ = out.flush();
            continue;
        }
        let command = match op.as_str() {
            "ADD_LAYER" => {
                let kind = LayerKind::parse(
                    &parts
                        .get(1)
                        .copied()
                        .unwrap_or("raster")
                        .to_ascii_lowercase(),
                )
                .unwrap_or(LayerKind::Raster);
                let name = parts.get(2).copied().unwrap_or("Calque").to_string();
                Some(SessionCommand::AddLayer { kind, name })
            }
            "SELECT_TOOL" => Some(SessionCommand::SelectTool(
                parts.get(1).copied().unwrap_or("brush").to_string(),
            )),
            "SET_NUMBER" => {
                let owner = parts.get(1).copied().unwrap_or("").to_string();
                let control = parts.get(2).copied().unwrap_or("").to_string();
                let value = parts
                    .get(3)
                    .and_then(|v| v.parse::<f64>().ok())
                    .unwrap_or(0.0);
                Some(SessionCommand::SetNumber {
                    owner_id: owner,
                    control_id: control,
                    value,
                })
            }
            "SET_CHOICE" => {
                let owner = parts.get(1).copied().unwrap_or("").to_string();
                let control = parts.get(2).copied().unwrap_or("").to_string();
                let value = parts.get(3).copied().unwrap_or("").to_string();
                Some(SessionCommand::SetChoice {
                    owner_id: owner,
                    control_id: control,
                    value,
                })
            }
            "BEGIN_STROKE" => Some(SessionCommand::BeginStroke {
                x: number(&parts, 1, 0.0),
                y: number(&parts, 2, 0.0),
                pressure: number(&parts, 3, 1.0),
                tilt_x: number(&parts, 4, 0.0),
                tilt_y: number(&parts, 5, 0.0),
            }),
            "UPDATE_STROKE" => Some(SessionCommand::UpdateStroke {
                x: number(&parts, 1, 0.0),
                y: number(&parts, 2, 0.0),
                pressure: number(&parts, 3, 1.0),
                tilt_x: number(&parts, 4, 0.0),
                tilt_y: number(&parts, 5, 0.0),
            }),
            "END_STROKE" => Some(SessionCommand::EndStroke),
            "CANCEL_STROKE" => Some(SessionCommand::CancelStroke),
            "UNDO" => Some(SessionCommand::Undo),
            "REDO" => Some(SessionCommand::Redo),
            _ => None,
        };
        let Some(command) = command else {
            let response = snapshot_json(&state, false, Some(&format!("unknown_op:{op}")));
            let _ = writeln!(out, "{response}");
            let _ = out.flush();
            continue;
        };
        match state.apply(command) {
            Ok(_) => {
                let response = snapshot_json(&state, true, None);
                let _ = writeln!(out, "{response}");
            }
            Err(error) => {
                let response = snapshot_json(&state, false, Some(&error.to_string()));
                let _ = writeln!(out, "{response}");
            }
        }
        let _ = out.flush();
    }
}
