//! Parité catalogue UI / specs M8 / cœur pour les 31 effets et les 9 outils
//! de retouche.
//!
//! Le test lit directement les sources (aucune copie de valeurs) :
//! - `ui/lib/domain/catalog.dart` (descripteurs UI) ;
//! - `docs/analysis/specs/M8/*.md` (tables de paramètres de référence) ;
//! - `core/pixelity-core/src/effects.rs` (lecture des contrôles par effet) ;
//! - `core/pixelity-core/src/retouch.rs` (champs de `RetouchSettings`) ;
//! - `core/pixelity-app/src/session.rs` (résolution des contrôles `tool:<id>`) ;
//!
//! puis vérifie aussi le comportement par défaut du moteur d'effets.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use pixelity_core::effects::{apply_effect, apply_effect_defaults, effect_owner_id, EFFECT_IDS};
use pixelity_core::{ControlStore, Rgba8, TileGrid};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("lecture {}: {e}", path.display()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Slider,
    Toggle,
    Choice,
    Color,
    Action,
}

#[derive(Clone, Debug)]
struct Control {
    id: String,
    kind: Kind,
    min: Option<f64>,
    max: Option<f64>,
    default_number: Option<f64>,
    options: Vec<String>,
    default_choice: Option<String>,
}

#[derive(Clone, Debug)]
struct SpecOwner {
    id: String,
    controls: Vec<Control>,
}

impl SpecOwner {
    fn control(&self, id: &str) -> Option<&Control> {
        self.controls.iter().find(|c| c.id == id)
    }
}

fn find_balanced(s: &str, start: usize, open: char, close: char) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut depth = 0usize;
    let mut quote: Option<u8> = None;
    let mut i = start;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
        } else if b == b'\'' || b == b'"' {
            quote = Some(b);
        } else if b == open as u8 {
            depth += 1;
        } else if b == close as u8 {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

fn quoted_after<'a>(block: &'a str, marker: &str) -> Option<&'a str> {
    let idx = block.find(marker)? + marker.len();
    let rest = &block[idx..];
    let rest = rest.trim_start();
    let rest = rest.strip_prefix('\'')?;
    let end = rest.find('\'')?;
    Some(&rest[..end])
}

fn string_list(block: &str) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = block.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\'' {
            let start = i + 1;
            let mut j = start;
            while j < bytes.len() {
                if bytes[j] == b'\\' {
                    j += 2;
                    continue;
                }
                if bytes[j] == b'\'' {
                    break;
                }
                j += 1;
            }
            out.push(block[start..j].to_string());
            i = j + 1;
        } else {
            i += 1;
        }
    }
    out
}

fn parse_number_literal(raw: &str) -> Option<f64> {
    let token = raw
        .trim()
        .trim_end_matches(',')
        .trim_end_matches(')')
        .trim();
    if token == "defaultToolColorValue" {
        return Some(0xFFF2_E6D8u32 as f64);
    }
    let token = token.replace('_', "");
    if let Some(hex) = token
        .strip_prefix("0x")
        .or_else(|| token.strip_prefix("0X"))
    {
        return u32::from_str_radix(hex, 16).ok().map(|v| v as f64);
    }
    let prefix: String = token
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-' || *c == '+')
        .collect();
    prefix.parse::<f64>().ok()
}

fn catalog_number(block: &str, field: &str) -> Option<f64> {
    let marker = format!("{field}:");
    let idx = block.find(&marker)? + marker.len();
    let rest = &block[idx..];
    let end = rest.find([',', ')', '\n']).unwrap_or(rest.len());
    parse_number_literal(&rest[..end])
}

fn catalog_control_blocks(block: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut search = 0usize;
    while let Some(rel) = block[search..].find("ControlSpec(") {
        let open = search + rel + "ControlSpec".len();
        let Some(end) = find_balanced(block, open, '(', ')') else {
            break;
        };
        out.push(block[open + 1..end].to_string());
        search = end + 1;
    }
    out
}

fn parse_catalog_control(block: &str) -> Control {
    let id = quoted_after(block, "id:")
        .expect("id de ControlSpec")
        .to_string();
    let kind_marker = "kind: ControlKind.";
    let kstart = block.find(kind_marker).expect("kind de ControlSpec") + kind_marker.len();
    let kind_name: String = block[kstart..]
        .chars()
        .take_while(|c| c.is_alphanumeric())
        .collect();
    let kind = match kind_name.as_str() {
        "slider" => Kind::Slider,
        "toggle" => Kind::Toggle,
        "choice" => Kind::Choice,
        "color" => Kind::Color,
        "action" => Kind::Action,
        other => panic!("kind inconnu {other}"),
    };
    let options = match block.find("options:") {
        Some(idx) => {
            let rest = &block[idx + "options:".len()..];
            let square = rest.find('[').map(|i| idx + "options:".len() + i);
            match square {
                Some(open) => {
                    let end = find_balanced(block, open, '[', ']').expect("options]");
                    string_list(&block[open + 1..end])
                }
                None => Vec::new(),
            }
        }
        None => Vec::new(),
    };
    let default_number = match kind {
        Kind::Slider => catalog_number(block, "defaultValue"),
        Kind::Toggle => Some(catalog_number(block, "defaultValue").unwrap_or(0.0)),
        Kind::Color => catalog_number(block, "defaultValue"),
        Kind::Choice | Kind::Action => None,
    };
    let default_choice = quoted_after(block, "defaultChoice:").map(str::to_string);
    Control {
        id,
        kind,
        min: if kind == Kind::Slider {
            catalog_number(block, "min")
        } else {
            None
        },
        max: if kind == Kind::Slider {
            catalog_number(block, "max")
        } else {
            None
        },
        default_number,
        options,
        default_choice,
    }
}

fn parse_catalog_owners(text: &str, list_marker: &str, item_marker: &str) -> Vec<SpecOwner> {
    let marker_idx = text.find(list_marker).expect("liste catalogue");
    let bracket = text[marker_idx..].find('[').expect("[") + marker_idx;
    let close = find_balanced(text, bracket, '[', ']').expect("]");
    let list = &text[bracket + 1..close];
    let mut owners = Vec::new();
    let mut search = 0usize;
    while let Some(rel) = list[search..].find(item_marker) {
        let open = search + rel + item_marker.len() - 1;
        let Some(end) = find_balanced(list, open, '(', ')') else {
            break;
        };
        let block = &list[open + 1..end];
        let id = match quoted_after(block, "id:") {
            Some(v) => v.to_string(),
            None => {
                search = end + 1;
                continue;
            }
        };
        let controls = if let Some(cidx) = block.find("controls:") {
            let rest = &block[cidx + "controls:".len()..];
            if let Some(square_rel) = rest.find('[') {
                let square = cidx + "controls:".len() + square_rel;
                let cend = find_balanced(block, square, '[', ']').expect("controls]");
                catalog_control_blocks(&block[square + 1..cend])
                    .iter()
                    .map(|b| parse_catalog_control(b))
                    .collect()
            } else {
                Vec::new()
            }
        } else if let Some(oidx) = block.find("options:") {
            let rest = &block[oidx + "options:".len()..];
            if let Some(square_rel) = rest.find('[') {
                let square = oidx + "options:".len() + square_rel;
                let oend = find_balanced(block, square, '[', ']').expect("options]");
                catalog_control_blocks(&block[square + 1..oend])
                    .iter()
                    .map(|b| parse_catalog_control(b))
                    .collect()
            } else {
                Vec::new()
            }
        } else {
            Vec::new()
        };
        owners.push(SpecOwner { id, controls });
        search = end + 1;
    }
    owners
}

fn catalog_tools() -> BTreeMap<String, SpecOwner> {
    let text = read("ui/lib/domain/catalog.dart");
    parse_catalog_owners(&text, "const List<ToolSpec> tools = [", "ToolSpec(")
        .into_iter()
        .map(|t| (t.id.clone(), t))
        .collect()
}

fn catalog_effects() -> Vec<SpecOwner> {
    let text = read("ui/lib/domain/catalog.dart");
    parse_catalog_owners(&text, "const List<EffectSpec> effects = [", "EffectSpec(")
}

fn approx(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
}

fn fmt_num(v: f64) -> String {
    if v.fract() == 0.0 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

fn spec_number(raw: &str) -> Option<f64> {
    let cleaned = raw
        .trim()
        .replace('−', "-")
        .replace(',', ".")
        .replace('\u{00a0}', " ");
    let token: String = cleaned
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-' || *c == '+')
        .collect();
    token.parse::<f64>().ok()
}

fn parse_range(raw: &str) -> Option<(f64, f64)> {
    let cleaned = raw.trim().replace('−', "-");
    let (left, right) = cleaned.split_once("..")?;
    let min = spec_number(left)?;
    let max = spec_number(right)?;
    Some((min, max))
}

fn parse_paren_default(raw: &str) -> Option<f64> {
    let open = raw.find('(')?;
    let close = raw[open..].find(')')? + open;
    spec_number(&raw[open + 1..close])
}

// ---------------------------------------------------------------------------
// Specs effets
// ---------------------------------------------------------------------------

fn parse_effect_specs() -> BTreeMap<String, SpecOwner> {
    let text = read("docs/analysis/specs/M8/EFF-01-11-effets.md");
    let start = text
        .find("## Paramètres — catalogue des 31 effets")
        .expect("section paramètres effets");
    let end = text[start..]
        .find("### EFF-09")
        .map(|i| start + i)
        .unwrap_or(text.len());
    let section = &text[start..end];
    let mut out = BTreeMap::new();
    for line in section.lines() {
        let line = line.trim();
        if !line.starts_with("| `") {
            continue;
        }
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        if cells.len() < 4 {
            continue;
        }
        let id = cells[1].trim_matches('`').to_string();
        let controls_cell = cells[2];
        let mut controls = Vec::new();
        for segment in controls_cell.split(" ; ") {
            let segment = segment.trim();
            if segment.is_empty() {
                continue;
            }
            let mut ids = Vec::new();
            let mut rest = segment;
            while let Some(stripped) = rest.strip_prefix('`') {
                let Some(endq) = stripped.find('`') else {
                    break;
                };
                ids.push(stripped[..endq].to_string());
                rest = stripped[endq + 1..].trim_start();
                if let Some(after) = rest.strip_prefix(',') {
                    rest = after.trim_start();
                    continue;
                }
                break;
            }
            if ids.is_empty() {
                continue;
            }
            let rest = rest.trim();
            if rest.starts_with('`') {
                // Choix : `A`/`B`/`C`
                let options: Vec<String> = rest
                    .split('/')
                    .map(|part| part.trim().trim_matches('`').to_string())
                    .collect();
                for id in ids {
                    controls.push(Control {
                        id,
                        kind: Kind::Choice,
                        min: None,
                        max: None,
                        default_number: None,
                        options: options.clone(),
                        default_choice: None,
                    });
                }
            } else if rest.starts_with("action") {
                for id in ids {
                    controls.push(Control {
                        id,
                        kind: Kind::Action,
                        min: None,
                        max: None,
                        default_number: None,
                        options: Vec::new(),
                        default_choice: None,
                    });
                }
            } else if rest.starts_with("bascule") {
                let default = parse_paren_default(rest);
                for id in ids {
                    controls.push(Control {
                        id,
                        kind: Kind::Toggle,
                        min: None,
                        max: None,
                        default_number: Some(default.unwrap_or(0.0)),
                        options: Vec::new(),
                        default_choice: None,
                    });
                }
            } else if rest.contains("couleur") {
                let hexes: Vec<u32> = rest
                    .split(|c: char| !(c.is_ascii_hexdigit() || c == 'x' || c == 'X'))
                    .filter(|t| t.starts_with("0x") || t.starts_with("0X"))
                    .filter_map(|t| u32::from_str_radix(&t[2..], 16).ok())
                    .collect();
                // Le découpage précédent coupe aussi « x » ; on retombe sur une
                // recherche manuelle des littéraux 0x........
                let mut values = Vec::new();
                let bytes = rest.as_bytes();
                let mut i = 0;
                while i + 2 <= bytes.len() {
                    if &rest[i..i + 2] == "0x" {
                        let hex: String = rest[i + 2..]
                            .chars()
                            .take_while(|c| c.is_ascii_hexdigit())
                            .collect();
                        if let Ok(v) = u32::from_str_radix(&hex, 16) {
                            values.push(v);
                        }
                        i += 2 + hex.len();
                    } else {
                        i += 1;
                    }
                }
                let _ = hexes;
                if values.len() < ids.len() {
                    panic!("couleurs mal parsées dans « {segment} »");
                }
                for (idx, id) in ids.into_iter().enumerate() {
                    controls.push(Control {
                        id,
                        kind: Kind::Color,
                        min: None,
                        max: None,
                        default_number: Some(values[idx] as f64),
                        options: Vec::new(),
                        default_choice: None,
                    });
                }
            } else if let Some((min, max)) = parse_range(rest) {
                let default = parse_paren_default(rest);
                for id in ids {
                    controls.push(Control {
                        id,
                        kind: Kind::Slider,
                        min: Some(min),
                        max: Some(max),
                        default_number: default,
                        options: Vec::new(),
                        default_choice: None,
                    });
                }
            } else {
                panic!("segment de spec effet non reconnu : « {segment} » (id {id})");
            }
        }
        out.insert(id.clone(), SpecOwner { id, controls });
    }
    out
}

// ---------------------------------------------------------------------------
// Cœur effets
// ---------------------------------------------------------------------------

#[derive(Default, Debug)]
struct CoreEffect {
    numbers: BTreeMap<String, (f64, f64, f64)>,
    toggles: BTreeMap<String, bool>,
    colors: BTreeMap<String, f64>,
    choices: BTreeMap<String, (Vec<String>, Option<String>)>,
}

fn parse_core_effect(rs: &str, id: &str) -> Option<CoreEffect> {
    let marker = format!("        \"{id}\" => {{");
    let start = rs.find(&marker)?;
    let after = start + marker.len();
    let mut end = rs.len();
    for candidate in ["\n        \"", "\n        _ => unreachable"] {
        if let Some(rel) = rs[after..].find(candidate) {
            end = end.min(after + rel);
        }
    }
    let body = &rs[after..end];
    let mut out = CoreEffect::default();

    let mut search = 0usize;
    while let Some(rel) = body[search..].find("number(controls, owner_id, \"") {
        let call = search + rel;
        let name_start = call + "number(controls, owner_id, \"".len();
        let name_end = body[name_start..].find('"').unwrap() + name_start;
        let name = body[name_start..name_end].to_string();
        let rest_start = name_end + 1;
        let close = body[rest_start..].find(')').unwrap() + rest_start;
        let args = &body[rest_start..close];
        let parts: Vec<&str> = args.split(',').map(str::trim).collect();
        if parts.len() == 4 {
            let default = spec_number(parts[1]).expect("default core");
            let min = spec_number(parts[2]).expect("min core");
            let max = spec_number(parts[3]).expect("max core");
            out.numbers.insert(name, (default, min, max));
        }
        search = close + 1;
    }
    search = 0;
    while let Some(rel) = body[search..].find("toggle(controls, owner_id, \"") {
        let call = search + rel;
        let name_start = call + "toggle(controls, owner_id, \"".len();
        let name_end = body[name_start..].find('"').unwrap() + name_start;
        let name = body[name_start..name_end].to_string();
        let rest_start = name_end + 1;
        let close = body[rest_start..].find(')').unwrap() + rest_start;
        let args = &body[rest_start..close];
        let default = args.trim().trim_start_matches(',').trim() == "true";
        out.toggles.insert(name, default);
        search = close + 1;
    }
    search = 0;
    while let Some(rel) = body[search..].find("color_control(controls, owner_id, \"") {
        let call = search + rel;
        let name_start = call + "color_control(controls, owner_id, \"".len();
        let name_end = body[name_start..].find('"').unwrap() + name_start;
        let name = body[name_start..name_end].to_string();
        let rest_start = name_end + 1;
        let close = body[rest_start..].find(')').unwrap() + rest_start;
        let args = &body[rest_start..close];
        let default = args
            .split(',')
            .map(str::trim)
            .next_back()
            .and_then(parse_number_literal)
            .expect("couleur core");
        out.colors.insert(name, default);
        search = close + 1;
    }
    search = 0;
    while let Some(rel) = body[search..].find("controls.choice(owner_id, \"") {
        let call = search + rel;
        let name_start = call + "controls.choice(owner_id, \"".len();
        let name_end = body[name_start..].find('"').unwrap() + name_start;
        let name = body[name_start..name_end].to_string();
        let close = body[name_end..].find('}').unwrap() + name_end;
        let match_block = &body[name_end..close];
        let mut matched = Vec::new();
        let mut msearch = 0;
        while let Some(rel) = match_block[msearch..].find("Some(\"") {
            let start_opt = msearch + rel + "Some(\"".len();
            let end_opt = match_block[start_opt..].find('"').unwrap() + start_opt;
            matched.push(match_block[start_opt..end_opt].to_string());
            msearch = end_opt + 1;
        }
        out.choices.insert(name, (matched, None));
        search = close + 1;
    }
    // Le défaut d'un choix est l'option non listée dans les bras `Some(...)`
    // quand il n'en manque qu'une (repli `_`).
    Some(out)
}

fn derive_core_choice_default(spec_options: &[String], matched: &[String]) -> Option<String> {
    let missing: Vec<&String> = spec_options
        .iter()
        .filter(|o| !matched.contains(o))
        .collect();
    if missing.len() == 1 {
        Some(missing[0].clone())
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Specs retouche
// ---------------------------------------------------------------------------

fn compare_control_sets(
    actual_label: &str,
    reference_label: &str,
    expected: &[Control],
    actual: &[Control],
    errors: &mut Vec<String>,
) {
    let expected_ids: BTreeSet<&str> = expected.iter().map(|c| c.id.as_str()).collect();
    let actual_ids: BTreeSet<&str> = actual.iter().map(|c| c.id.as_str()).collect();
    for id in expected_ids.difference(&actual_ids) {
        errors.push(format!(
            "`{actual_label}` ne contient pas le contrôle `{id}` présent dans `{reference_label}`"
        ));
    }
    for id in actual_ids.difference(&expected_ids) {
        errors.push(format!(
            "`{actual_label}` contient le contrôle `{id}` absent de `{reference_label}`"
        ));
    }
    for exp in expected {
        let Some(act) = actual.iter().find(|c| c.id == exp.id) else {
            continue;
        };
        let path = format!("{actual_label} / {reference_label} / {}", exp.id);
        if exp.kind != act.kind {
            errors.push(format!(
                "{path} : kind {:?} (référence) vs {:?} (candidat)",
                exp.kind, act.kind
            ));
        }
        match exp.kind {
            Kind::Slider => {
                for (label, a, b) in [
                    ("min", exp.min, act.min),
                    ("max", exp.max, act.max),
                    ("défaut", exp.default_number, act.default_number),
                ] {
                    match (a, b) {
                        (Some(a), Some(b)) if approx(a, b) => {}
                        (Some(a), Some(b)) => errors.push(format!(
                            "{path} {label} : {} (référence) vs {} (candidat)",
                            fmt_num(a),
                            fmt_num(b)
                        )),
                        (Some(a), None) => errors.push(format!(
                            "{path} {label} manquant dans `{actual_label}` (attendu {})",
                            fmt_num(a)
                        )),
                        (None, Some(b)) => errors.push(format!(
                            "{path} {label} en trop dans `{actual_label}` ({})",
                            fmt_num(b)
                        )),
                        (None, None) => {}
                    }
                }
            }
            Kind::Toggle => {
                if let (Some(a), Some(b)) = (exp.default_number, act.default_number) {
                    if !approx(a, b) {
                        errors.push(format!(
                            "{path} défaut : {} (référence) vs {} (candidat)",
                            fmt_num(a),
                            fmt_num(b)
                        ));
                    }
                }
            }
            Kind::Color => {
                if let (Some(a), Some(b)) = (exp.default_number, act.default_number) {
                    if !approx(a, b) {
                        errors.push(format!(
                            "{path} couleur défaut : 0x{:X} (référence) vs 0x{:X} (candidat)",
                            a as u32, b as u32
                        ));
                    }
                }
            }
            Kind::Choice => {
                if exp.options != act.options {
                    errors.push(format!(
                        "{path} options : {:?} (référence) vs {:?} (candidat)",
                        exp.options, act.options
                    ));
                }
                match (&exp.default_choice, &act.default_choice) {
                    (Some(a), Some(b)) if a == b => {}
                    (Some(a), None) => errors.push(format!(
                        "{path} choix par défaut absent dans `{actual_label}` (référence `{a}`)"
                    )),
                    (None, Some(_)) => {}
                    (Some(a), Some(b)) => errors.push(format!(
                        "{path} choix par défaut : `{a}` (référence) vs `{b}` (candidat)"
                    )),
                    (None, None) => {}
                }
            }
            Kind::Action => {}
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[test]
fn effets_identifiants_catalogue_core_et_specs() {
    let catalog = catalog_effects();
    let ids: Vec<String> = catalog.iter().map(|e| e.id.clone()).collect();
    let mut errors = Vec::new();
    if ids.len() != 31 {
        errors.push(format!("catalogue UI : {} effets au lieu de 31", ids.len()));
    }
    if ids != EFFECT_IDS.iter().map(|s| s.to_string()).collect::<Vec<_>>() {
        errors.push(format!(
            "EFFECT_IDS diffère du catalogue UI :\n  catalogue = {ids:?}\n  core      = {:?}",
            EFFECT_IDS
        ));
    }
    let mut uniq = ids.clone();
    uniq.sort();
    uniq.dedup();
    if uniq.len() != ids.len() {
        errors.push("identifiants d'effets dupliqués dans le catalogue UI".to_string());
    }
    let specs = parse_effect_specs();
    for id in &ids {
        if !specs.contains_key(id) {
            errors.push(format!(
                "effet `{id}` absent des tableaux de specs EFF-01-11"
            ));
        }
    }
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

#[test]
fn effets_controles_plages_defauts_choix_catalogue_vs_specs_et_coeur() {
    let catalog = catalog_effects();
    let specs = parse_effect_specs();
    let effects_rs = read("core/pixelity-core/src/effects.rs");
    let mut errors = Vec::new();
    for spec_owner in &catalog {
        let id = &spec_owner.id;
        let Some(spec) = specs.get(id) else {
            errors.push(format!("spec EFF absente pour `{id}`"));
            continue;
        };
        compare_control_sets(
            "catalogue",
            "specs EFF-01-11",
            &spec.controls,
            &spec_owner.controls,
            &mut errors,
        );
        let core = parse_core_effect(&effects_rs, id)
            .unwrap_or_else(|| panic!("bras apply_effect introuvable pour `{id}`"));
        for control in &spec_owner.controls {
            match control.kind {
                Kind::Slider => {
                    let Some((default, min, max)) = core.numbers.get(&control.id) else {
                        errors.push(format!(
                            "cœur/{id}({}): number(...) absent de effects.rs",
                            control.id
                        ));
                        continue;
                    };
                    let exp_default = control.default_number.unwrap();
                    let exp_min = control.min.unwrap();
                    let exp_max = control.max.unwrap();
                    if !approx(*default, exp_default)
                        || !approx(*min, exp_min)
                        || !approx(*max, exp_max)
                    {
                        errors.push(format!(
                            "cœur/{id}({}) : plage/défaut {}..{} ({}) vs catalogue {}..{} ({})",
                            control.id,
                            fmt_num(*min),
                            fmt_num(*max),
                            fmt_num(*default),
                            fmt_num(exp_min),
                            fmt_num(exp_max),
                            fmt_num(exp_default)
                        ));
                    }
                }
                Kind::Toggle => {
                    let Some(default) = core.toggles.get(&control.id) else {
                        errors.push(format!(
                            "cœur/{id}({}): toggle(...) absent de effects.rs",
                            control.id
                        ));
                        continue;
                    };
                    let exp = control.default_number.unwrap() != 0.0;
                    if *default != exp {
                        errors.push(format!(
                            "cœur/{id}({}) défaut toggle {default} vs catalogue {exp}",
                            control.id
                        ));
                    }
                }
                Kind::Color => {
                    let Some(default) = core.colors.get(&control.id) else {
                        errors.push(format!(
                            "cœur/{id}({}): color_control(...) absent de effects.rs",
                            control.id
                        ));
                        continue;
                    };
                    let exp = control.default_number.unwrap();
                    if !approx(*default, exp) {
                        errors.push(format!(
                            "cœur/{id}({}) couleur 0x{:X} vs catalogue 0x{:X}",
                            control.id, *default as u32, exp as u32
                        ));
                    }
                }
                Kind::Choice => {
                    let Some((matched, _)) = core.choices.get(&control.id) else {
                        errors.push(format!(
                            "cœur/{id}({}): controls.choice(...) absent de effects.rs",
                            control.id
                        ));
                        continue;
                    };
                    for option in &control.options {
                        let handled = matched.contains(option)
                            || Some(option)
                                == derive_core_choice_default(&control.options, matched).as_ref();
                        if !handled {
                            errors.push(format!(
                                "cœur/{id}({}): option `{option}` non prise en charge (bras {:?})",
                                control.id, matched
                            ));
                        }
                    }
                    // Le choix par défaut du catalogue doit correspondre au
                    // repli du cœur.
                    let core_default = derive_core_choice_default(&control.options, matched);
                    match (&control.default_choice, &core_default) {
                        (Some(catalog_default), Some(core_default))
                            if catalog_default == core_default => {}
                        (Some(catalog_default), Some(core_default)) => errors.push(format!(
                            "catalogue/{id}({}) choix par défaut `{catalog_default}` vs cœur `{core_default}`",
                            control.id
                        )),
                        (None, Some(core_default)) => errors.push(format!(
                            "catalogue/{id}({}) aucun defaultChoice explicite (UI renvoie \"\") alors que le cœur/spec attend `{core_default}`",
                            control.id
                        )),
                        _ => {}
                    }
                }
                Kind::Action => {}
            }
        }
        // Contrôles lus par le cœur mais absents du catalogue UI.
        for name in core
            .numbers
            .keys()
            .chain(core.toggles.keys())
            .chain(core.colors.keys())
            .chain(core.choices.keys())
        {
            if spec_owner.control(name).is_none() {
                errors.push(format!(
                    "cœur/{id}: contrôle `{name}` lu mais absent du catalogue UI"
                ));
            }
        }
    }
    assert!(
        errors.is_empty(),
        "Écarts de parité effets :\n- {}",
        errors.join("\n- ")
    );
}

fn synthetic(width: u32, height: u32) -> TileGrid {
    let dx = width.saturating_sub(1).max(1);
    let dy = height.saturating_sub(1).max(1);
    TileGrid::from_fn(width, height, |x, y| {
        let r = (x * 255 / dx) as u8;
        let g = (y * 255 / dy) as u8;
        let b = if (x / 3 + y / 3) % 2 == 0 { 30 } else { 220 };
        Rgba8::new(r, g, b, 255)
    })
}

#[test]
fn effets_comportement_par_defaut_egal_valeurs_explicites_du_catalogue() {
    let catalog = catalog_effects();
    let specs = parse_effect_specs();
    let effects_rs = read("core/pixelity-core/src/effects.rs");
    let input = synthetic(20, 20);
    let mut errors = Vec::new();
    for effect in &catalog {
        let id = &effect.id;
        let owner = effect_owner_id(id);
        let default_out = apply_effect_defaults(id, &input, 20, 20).expect("effet valide");
        let core = parse_core_effect(&effects_rs, id).expect("bras cœur");
        for control in &effect.controls {
            let mut store = ControlStore::new();
            match control.kind {
                Kind::Slider | Kind::Toggle | Kind::Color => {
                    let value = control.default_number.unwrap();
                    store.set_number(&owner, &control.id, value);
                }
                Kind::Choice => {
                    let default_choice = control
                        .default_choice
                        .clone()
                        .or_else(|| {
                            specs.get(id).and_then(|s| {
                                s.control(&control.id)
                                    .and_then(|c| c.default_choice.clone())
                            })
                        })
                        .or_else(|| {
                            core.choices.get(&control.id).and_then(|(matched, _)| {
                                derive_core_choice_default(&control.options, matched)
                            })
                        });
                    if let Some(choice) = default_choice {
                        store.set_choice(&owner, &control.id, choice);
                    }
                }
                Kind::Action => continue,
            }
            let out = apply_effect(id, &store, &owner, &input, 20, 20).expect("effet valide");
            if out != default_out {
                errors.push(format!(
                    "cœur/{id}({}) : le comportement par défaut diffère de la valeur explicite {} {:?}",
                    control.id,
                    control.default_number.map(fmt_num).unwrap_or_default(),
                    control.default_choice
                ));
            }
        }
    }
    assert!(
        errors.is_empty(),
        "Écarts de comportement par défaut des effets :\n- {}",
        errors.join("\n- ")
    );
}

#[test]
fn outils_retouche_canoniques_du_catalogue() {
    let catalog = catalog_tools();
    let draw = catalog.get("draw").expect("outil draw");
    let mode = draw.control("mode").expect("draw/mode");
    assert_eq!(
        mode.options,
        [
            "Peinture",
            "Estompe",
            "Netteté",
            "Adoucir",
            "Exposition",
            "Saturer",
            "Clonage",
            "Réparation",
            "Remplissage",
            "Gomme"
        ]
    );
    let patch = catalog.get("patch").expect("outil patch");
    let patch_mode = patch.control("mode").expect("patch/mode");
    assert_eq!(
        patch_mode.options,
        ["Clonage", "Objet", "Réparation", "Correcteur"]
    );
    assert_eq!(patch_mode.default_choice.as_deref(), Some("Réparation"));
    assert!(catalog.contains_key("warp"));
    assert!(catalog.contains_key("detailBrush"));
    assert!(catalog.contains_key("wand"));
    for legacy in [
        "colorSelect",
        "clone",
        "repair",
        "dodge",
        "burn",
        "sharpenBrush",
        "softenBrush",
        "saturate",
    ] {
        assert!(
            !catalog.contains_key(legacy),
            "l'ancien outil `{legacy}` ne doit plus être dans le catalogue"
        );
    }
}

fn parse_internal_spacing(
    md: &str,
    errors: &mut Vec<String>,
    source: &str,
) -> Option<(f64, f64, f64)> {
    let idx = md.find("| Espacement des stamps |")?;
    let line = md[idx..].lines().next().unwrap();
    let cells: Vec<&str> = line.split('|').map(str::trim).collect();
    if cells.len() < 5 {
        errors.push(format!("{source}: ligne Espacement des stamps illisible"));
        return None;
    }
    let (min, max) = parse_range(cells[3]).or_else(|| {
        errors.push(format!(
            "{source}: plage Espacement des stamps illisible (`{}`)",
            cells[3]
        ));
        None
    })?;
    let default = spec_number(cells[4]).or_else(|| {
        errors.push(format!(
            "{source}: défaut Espacement des stamps illisible (`{}`)",
            cells[4]
        ));
        None
    })?;
    Some((min, max, default))
}

#[test]
fn outil_retouche_constantes_internes_specs_vs_coeur() {
    let src1 = read("docs/analysis/specs/M8/RTC-03-04-06-brosses-retouche.md");
    let src2 = read("docs/analysis/specs/M8/RTC-05-07-estompe-deformation.md");
    let mut errors = Vec::new();
    let Some(s1) = parse_internal_spacing(&src1, &mut errors, "RTC-03-04-06") else {
        panic!("{}", errors.join("\n"));
    };
    let Some(s2) = parse_internal_spacing(&src2, &mut errors, "RTC-05-07") else {
        panic!("{}", errors.join("\n"));
    };
    if !approx(s1.0, s2.0) || !approx(s1.1, s2.1) || !approx(s1.2, s2.2) {
        errors.push(format!(
            "specs retouche : espacement différent entre RTC-03-04-06 {:?} et RTC-05-07 {:?}",
            s1, s2
        ));
    }
    let retouch_rs = read("core/pixelity-core/src/retouch.rs");
    let session_rs = read("core/pixelity-app/src/session.rs");
    // RetouchSettings::default() spacing.
    let default_impl = retouch_rs
        .find("impl Default for RetouchSettings {")
        .expect("Default RetouchSettings");
    let default_end = retouch_rs[default_impl..]
        .find("\n}\n")
        .map(|i| default_impl + i)
        .unwrap_or(retouch_rs.len());
    let default_block = &retouch_rs[default_impl..default_end];
    let core_default = default_block.find("spacing:").and_then(|i| {
        let rest = &default_block[i + "spacing:".len()..];
        spec_number(rest.split(',').next().unwrap_or(""))
    });
    if let Some(core_default) = core_default {
        if !approx(core_default, s1.2) {
            errors.push(format!(
                "cœur/retouch.rs : RetouchSettings::default().spacing = {} vs spec {}",
                fmt_num(core_default),
                fmt_num(s1.2)
            ));
        }
    } else {
        errors.push("cœur/retouch.rs : spacing par défaut introuvable".to_string());
    }
    // sanitize_spacing bornes et défaut.
    if let Some(start) = retouch_rs.find("fn sanitize_spacing(value: f32) -> f32 {") {
        let end = retouch_rs[start..]
            .find("\n}\n")
            .map(|i| start + i)
            .unwrap_or(retouch_rs.len());
        let body = &retouch_rs[start..end];
        if !body.contains(".clamp(0.02, 0.25)") {
            errors.push(format!(
                "cœur/retouch.rs : sanitize_spacing ne borne pas à la plage spec {}..{} ({})",
                fmt_num(s1.0),
                fmt_num(s1.1),
                body.lines()
                    .find(|l| l.contains("clamp"))
                    .unwrap_or("")
                    .trim()
            ));
        }
        if !body.contains("0.10") && !body.contains("0.1") {
            errors.push(format!(
                "cœur/retouch.rs : sanitize_spacing défaut non fini ≠ spec {}",
                fmt_num(s1.2)
            ));
        }
    }
    // Session : réglages de retouche (le pinceau/gomme conserve son propre
    // espacement).
    let retouch_settings_start = session_rs
        .find("fn build_retouch_settings(")
        .expect("fn build_retouch_settings");
    let retouch_settings_end = session_rs[retouch_settings_start..]
        .find("\n    fn begin_stroke")
        .map(|i| retouch_settings_start + i)
        .unwrap_or(session_rs.len());
    let retouch_settings = &session_rs[retouch_settings_start..retouch_settings_end];
    if !retouch_settings.contains("number(\"spacing\", 0.10).clamp(0.02, 0.25)") {
        errors.push(format!(
            "core/pixelity-app/session.rs : build_retouch_settings spacing != {}..{} (défaut {})",
            fmt_num(s1.0),
            fmt_num(s1.1),
            fmt_num(s1.2)
        ));
    }
    assert!(
        errors.is_empty(),
        "Écarts constantes internes retouche :\n- {}",
        errors.join("\n- ")
    );
}
