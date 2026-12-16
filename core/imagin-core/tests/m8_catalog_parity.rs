//! Parité catalogue UI / specs M8 / cœur pour les 31 effets et les 9 outils
//! de retouche.
//!
//! Le test lit directement les sources (aucune copie de valeurs) :
//! - `ui/lib/domain/catalog.dart` (descripteurs UI) ;
//! - `docs/analysis/specs/M8/*.md` (tables de paramètres de référence) ;
//! - `core/imagin-core/src/effects.rs` (lecture des contrôles par effet) ;
//! - `core/imagin-core/src/retouch.rs` (champs de `RetouchSettings`) ;
//! - `core/imagin-app/src/session.rs` (résolution des contrôles `tool:<id>`) ;
//!
//! puis vérifie aussi le comportement par défaut du moteur d'effets.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use imagin_core::effects::{apply_effect, apply_effect_defaults, effect_owner_id, EFFECT_IDS};
use imagin_core::{ControlStore, Rgba8, TileGrid};

const RETOUCH_TOOLS: [&str; 9] = [
    "clone",
    "repair",
    "smudge",
    "dodge",
    "burn",
    "sharpenBrush",
    "softenBrush",
    "saturate",
    "warp",
];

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
    name: Option<String>,
    icon: Option<String>,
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
        let name = quoted_after(block, "name:").map(str::to_string);
        let icon = {
            let marker = "icon: Icons.";
            block.find(marker).and_then(|i| {
                let rest = &block[i + marker.len()..];
                let name: String = rest
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .collect();
                if name.is_empty() {
                    None
                } else {
                    Some(name)
                }
            })
        };
        owners.push(SpecOwner {
            id,
            controls,
            name,
            icon,
        });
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
        out.insert(
            id.clone(),
            SpecOwner {
                id,
                controls,
                name: None,
                icon: None,
            },
        );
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

fn parse_retouch_choice_tables() -> BTreeMap<String, SpecOwner> {
    let mut out = BTreeMap::new();
    for file in [
        "docs/analysis/specs/M8/RTC-03-04-06-brosses-retouche.md",
        "docs/analysis/specs/M8/RTC-05-07-estompe-deformation.md",
    ] {
        let text = read(file);
        let Some(start) = text.find("### Contrôles du catalogue") else {
            continue;
        };
        let end = text[start..]
            .find("### Paramètres internes")
            .map(|i| start + i)
            .unwrap_or(text.len());
        let mut last_ranges: Option<Vec<String>> = None;
        let mut last_defaults: Option<Vec<String>> = None;
        for line in text[start..end].lines() {
            let line = line.trim();
            if !line.starts_with("| `") {
                continue;
            }
            let cells: Vec<&str> = line.split('|').map(str::trim).collect();
            if cells.len() < 6 {
                continue;
            }
            let tool_cell = cells[1];
            let Some(open) = tool_cell.find('`') else {
                continue;
            };
            let Some(close) = tool_cell[open + 1..].find('`').map(|i| open + 1 + i) else {
                continue;
            };
            let tool = tool_cell[open + 1..close].to_string();
            let ids: Vec<String> = cells[2]
                .split(',')
                .map(|part| part.trim().trim_matches('`').to_string())
                .filter(|s| !s.is_empty())
                .collect();
            let ranges: Vec<String> = if cells[3] == "idem" {
                last_ranges.clone().expect("« idem » sans ligne précédente")
            } else {
                cells[3]
                    .split(" ; ")
                    .map(|s| s.trim().to_string())
                    .collect()
            };
            let defaults: Vec<String> = if cells[4] == "idem" {
                last_defaults
                    .clone()
                    .expect("« idem » sans ligne précédente")
            } else {
                cells[4]
                    .split(" ; ")
                    .map(|s| s.trim().to_string())
                    .collect()
            };
            last_ranges = Some(ranges.clone());
            last_defaults = Some(defaults.clone());
            if ids.len() != ranges.len() || ids.len() != defaults.len() {
                panic!("ligne de contrôle retouche mal formée : {line}");
            }
            let mut controls = Vec::new();
            for ((id, range), default) in ids
                .into_iter()
                .zip(ranges.iter().map(String::as_str))
                .zip(defaults.iter().map(String::as_str))
            {
                if let Some((min, max)) = parse_range(range) {
                    controls.push(Control {
                        id,
                        kind: Kind::Slider,
                        min: Some(min),
                        max: Some(max),
                        default_number: spec_number(default),
                        options: Vec::new(),
                        default_choice: None,
                    });
                } else if range.starts_with('`') {
                    let options: Vec<String> = range
                        .split('/')
                        .map(|part| part.trim().trim_matches('`').to_string())
                        .collect();
                    controls.push(Control {
                        id,
                        kind: Kind::Choice,
                        min: None,
                        max: None,
                        default_number: None,
                        options,
                        default_choice: Some(default.trim_matches('`').to_string()),
                    });
                } else if range.replace(' ', "") == "0/1" {
                    controls.push(Control {
                        id,
                        kind: Kind::Toggle,
                        min: None,
                        max: None,
                        default_number: spec_number(default),
                        options: Vec::new(),
                        default_choice: None,
                    });
                } else {
                    panic!("plage retouche non reconnue : « {range} »");
                }
            }
            out.insert(
                tool.clone(),
                SpecOwner {
                    id: tool,
                    controls,
                    name: None,
                    icon: None,
                },
            );
        }
    }
    // Tables détaillées RTC-01/02 (repair, clone).
    let text = read("docs/analysis/specs/M8/RTC-01-02-reparation-clone.md");
    for tool in ["repair", "clone"] {
        let heading = format!("### Outil `{tool}`");
        let start = text
            .find(&heading)
            .unwrap_or_else(|| panic!("section {heading}"));
        let rest = &text[start + heading.len()..];
        let end = rest.find("\n### ").unwrap_or(rest.len());
        let section = &rest[..end];
        let mut controls = Vec::new();
        for line in section.lines() {
            let line = line.trim();
            if !line.starts_with("| `") {
                continue;
            }
            let cells: Vec<&str> = line.split('|').map(str::trim).collect();
            if cells.len() < 6 {
                continue;
            }
            let id = cells[1].trim_matches('`').to_string();
            match cells[2] {
                "curseur" => {
                    let (min, max) = parse_range(cells[3]).expect("plage curseur");
                    controls.push(Control {
                        id,
                        kind: Kind::Slider,
                        min: Some(min),
                        max: Some(max),
                        default_number: spec_number(cells[4]),
                        options: Vec::new(),
                        default_choice: None,
                    });
                }
                "choix" => {
                    let options: Vec<String> = cells[3]
                        .split(',')
                        .map(|part| part.trim().trim_matches('`').to_string())
                        .collect();
                    controls.push(Control {
                        id,
                        kind: Kind::Choice,
                        min: None,
                        max: None,
                        default_number: None,
                        options,
                        default_choice: Some(cells[4].trim_matches('`').to_string()),
                    });
                }
                "bascule" => {
                    controls.push(Control {
                        id,
                        kind: Kind::Toggle,
                        min: None,
                        max: None,
                        default_number: spec_number(cells[4]),
                        options: Vec::new(),
                        default_choice: None,
                    });
                }
                other => panic!("type retouche inconnu {other}"),
            }
        }
        out.insert(
            tool.to_string(),
            SpecOwner {
                id: tool.to_string(),
                controls,
                name: None,
                icon: None,
            },
        );
    }
    out
}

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
    let effects_rs = read("core/imagin-core/src/effects.rs");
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
    let effects_rs = read("core/imagin-core/src/effects.rs");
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
fn outils_retouche_identifiants_et_controles_catalogue_specs_et_coeur() {
    let catalog = catalog_tools();
    let specs = parse_retouch_choice_tables();
    let retouch_rs = read("core/imagin-core/src/retouch.rs");
    let session_rs = read("core/imagin-app/src/session.rs");
    let mut errors = Vec::new();

    // Champs de RetouchSettings.
    let struct_marker = "pub struct RetouchSettings {";
    let struct_start = retouch_rs
        .find(struct_marker)
        .expect("struct RetouchSettings")
        + struct_marker.len();
    let struct_end = retouch_rs[struct_start..].find("\n}").unwrap() + struct_start;
    let fields: BTreeSet<String> = retouch_rs[struct_start..struct_end]
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            line.strip_prefix("pub ")
                .and_then(|rest| rest.split(':').next())
                .map(|name| name.trim().to_string())
        })
        .collect();

    for tool in RETOUCH_TOOLS {
        let Some(catalog_tool) = catalog.get(tool) else {
            errors.push(format!("outil `{tool}` absent du catalogue UI"));
            continue;
        };
        let Some(spec) = specs.get(tool) else {
            errors.push(format!("spec M8 absente pour l'outil `{tool}`"));
            continue;
        };
        compare_control_sets(
            &format!("catalogue outil:{tool}"),
            "specs M8",
            &spec.controls,
            &catalog_tool.controls,
            &mut errors,
        );
        for control in &catalog_tool.controls {
            let expected_field = match (tool, control.id.as_str()) {
                ("warp", "mode") => "warp_mode".to_string(),
                ("repair", "mode") => "repair_mode".to_string(),
                ("clone", "aligned") => "aligned".to_string(),
                ("clone", "sampleAll") | ("repair", "sampleAll") => "sample_all".to_string(),
                (_, id) => id.to_string(),
            };
            if !fields.contains(&expected_field) {
                errors.push(format!(
                    "cœur/retouch.rs : champ RetouchSettings `{expected_field}` absent pour l'outil `{tool}` contrôle `{}`",
                    control.id
                ));
            }
        }
    }

    // Session : mapping outil -> libellé/icône/taille par défaut.
    let retouch_tool_fn = session_rs
        .find("fn retouch_tool(tool: &str)")
        .expect("fn retouch_tool");
    let retouch_tool_end = session_rs[retouch_tool_fn..]
        .find("\n    /// Réglages de retouche")
        .map(|i| retouch_tool_fn + i)
        .unwrap_or(session_rs.len());
    let retouch_tool_body = &session_rs[retouch_tool_fn..retouch_tool_end];
    for tool in RETOUCH_TOOLS {
        let Some(catalog_tool) = catalog.get(tool) else {
            continue;
        };
        let marker = format!("\"{tool}\" => Some((");
        let Some(start) = retouch_tool_body.find(&marker) else {
            errors.push(format!(
                "core/imagin-app/session.rs: outil `{tool}` absent de retouch_tool()"
            ));
            continue;
        };
        let rest = &retouch_tool_body[start + marker.len()..];
        let end = rest.find("))").unwrap_or(rest.len());
        let entry = &rest[..end];
        let strings = string_list(entry);
        // [RetouchKind?] les chaînes littérales sont libellé, icône ; le kind
        // est `RetouchKind::X` sans guillemets.
        if strings.len() >= 2 {
            let label = &strings[0];
            let icon = &strings[1];
            if catalog_tool.name.as_deref() != Some(label.as_str()) {
                errors.push(format!(
                    "session/{tool}: libellé `{label}` vs catalogue {:?}",
                    catalog_tool.name
                ));
            }
            if catalog_tool.icon.as_deref() != Some(icon.as_str()) {
                errors.push(format!(
                    "session/{tool}: icône `{icon}` vs catalogue {:?}",
                    catalog_tool.icon
                ));
            }
        }
        let size = entry
            .trim()
            .trim_end_matches(',')
            .rsplit(',')
            .next()
            .and_then(|s| s.trim().parse::<f64>().ok());
        let catalog_size = catalog_tool.control("size").and_then(|c| c.default_number);
        match (size, catalog_size) {
            (Some(a), Some(b)) if approx(a, b) => {}
            (a, b) => errors.push(format!(
                "session/{tool}: taille par défaut {:?} vs catalogue {:?}",
                a, b
            )),
        }
    }

    // Session : contrôles effectivement lus dans build_retouch_settings().
    let settings_fn = session_rs
        .find("fn build_retouch_settings(")
        .expect("fn build_retouch_settings");
    let settings_end = session_rs[settings_fn..]
        .find("\n    fn begin_stroke")
        .map(|i| settings_fn + i)
        .unwrap_or(session_rs.len());
    let settings_body = &session_rs[settings_fn..settings_end];
    let numeric_defaults: BTreeMap<String, f64> = {
        let mut map = BTreeMap::new();
        let mut search = 0usize;
        while let Some(rel) = settings_body[search..].find("number(\"") {
            let start = search + rel + "number(\"".len();
            let Some(endq) = settings_body[start..].find('"') else {
                break;
            };
            let name = settings_body[start..start + endq].to_string();
            let after = start + endq + 1;
            let rest = &settings_body[after..];
            let rest = rest.trim_start().trim_start_matches(',').trim_start();
            let token: String = rest
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
                .collect();
            if let Ok(v) = token.parse::<f64>() {
                map.insert(name, v);
            }
            search = after;
        }
        map
    };
    let range_default = settings_body
        .find("choice(&owner, \"range\")")
        .and_then(|i| {
            let rest = &settings_body[i..];
            rest.find(".unwrap_or(\"").map(|j| {
                rest[j + ".unwrap_or(\"".len()..]
                    .split('"')
                    .next()
                    .unwrap()
                    .to_string()
            })
        });
    let choice_defaults: Vec<String> = settings_body
        .match_indices("choice(&owner, \"mode\")")
        .filter_map(|(i, _)| {
            let rest = &settings_body[i..];
            rest.find(".unwrap_or(\"").map(|j| {
                rest[j + ".unwrap_or(\"".len()..]
                    .split('"')
                    .next()
                    .unwrap()
                    .to_string()
            })
        })
        .collect();
    let warp_default = choice_defaults.first().cloned();
    let repair_default = choice_defaults.get(1).cloned();
    let strength_defaults: BTreeMap<String, f64> = {
        let mut map = BTreeMap::new();
        if let Some(start) = settings_body.find("let strength_default = match kind {") {
            let body_start = start + "let strength_default = match kind {".len();
            if let Some(end) = settings_body[body_start..].find("};") {
                for line in settings_body[body_start..body_start + end].lines() {
                    let line = line.trim();
                    if let Some((kinds, value)) = line.split_once("=>") {
                        let value = value.trim().trim_end_matches(',').trim();
                        if let Ok(v) = value.parse::<f64>() {
                            for kind in kinds.split('|') {
                                let kind = kind.trim().trim_start_matches("RetouchKind::");
                                if !kind.is_empty() {
                                    map.insert(kind.to_string(), v);
                                }
                            }
                        }
                    }
                }
            }
        }
        map
    };

    for tool in RETOUCH_TOOLS {
        let Some(catalog_tool) = catalog.get(tool) else {
            continue;
        };
        let kind = match tool {
            "clone" => "Clone",
            "repair" => "Repair",
            "smudge" => "Smudge",
            "dodge" => "Dodge",
            "burn" => "Burn",
            "sharpenBrush" => "Sharpen",
            "softenBrush" => "Soften",
            "saturate" => "Saturate",
            "warp" => "Warp",
            _ => unreachable!(),
        };
        for control in &catalog_tool.controls {
            let handled = match control.id.as_str() {
                "size" => true,
                "mode" => settings_body.contains("choice(&owner, \"mode\")"),
                "range" => settings_body.contains("choice(&owner, \"range\")"),
                other => settings_body.contains(&format!("number(\"{other}\"")),
            };
            if !handled {
                errors.push(format!(
                    "session/{tool}({}): contrôle du catalogue non lu dans build_retouch_settings() (sauf mode de warp)",
                    control.id
                ));
            }
            if !handled {
                continue;
            }
            let expected = control
                .default_number
                .or_else(|| control.default_choice.as_ref().map(|_| f64::NAN));
            let actual = match control.id.as_str() {
                "size" => {
                    // Taille par défaut passée via retouch_tool ; déjà vérifiée
                    // au-dessus, on saute la comparaison ici.
                    continue;
                }
                "strength" => strength_defaults
                    .get(kind)
                    .or_else(|| strength_defaults.get("_"))
                    .copied(),
                "range" => range_default.as_deref().map(|s| {
                    if Some(s.to_string()) == control.default_choice {
                        0.0
                    } else {
                        -1.0
                    }
                }),
                "mode" if tool == "warp" => warp_default.as_deref().map(|s| {
                    if Some(s.to_string()) == control.default_choice {
                        0.0
                    } else {
                        -1.0
                    }
                }),
                "mode" => repair_default.as_deref().map(|s| {
                    if Some(s.to_string()) == control.default_choice {
                        0.0
                    } else {
                        -1.0
                    }
                }),
                other => numeric_defaults.get(other).copied(),
            };
            if control.kind == Kind::Choice {
                let actual_choice = match control.id.as_str() {
                    "range" => range_default.clone(),
                    "mode" if tool == "warp" => warp_default.clone(),
                    "mode" => repair_default.clone(),
                    _ => None,
                };
                match (&control.default_choice, &actual_choice) {
                    (Some(a), Some(b)) if a == b => {}
                    (Some(a), Some(b)) => errors.push(format!(
                        "session/{tool}({}) choix par défaut `{b}` vs catalogue `{a}`",
                        control.id
                    )),
                    (None, Some(b)) => errors.push(format!(
                        "catalogue/{tool}({}) aucun defaultChoice explicite (UI renvoie \"\") alors que la session utilise `{b}`",
                        control.id
                    )),
                    _ => {}
                }
                continue;
            }
            if let (Some(exp), Some(act)) = (control.default_number, actual) {
                if control.id == "finger" {
                    let act = if act > 0.5 { 1.0 } else { 0.0 };
                    if !approx(act, exp) {
                        errors.push(format!(
                            "session/{tool}({}) défaut {} vs catalogue {}",
                            control.id,
                            fmt_num(act),
                            fmt_num(exp)
                        ));
                    }
                } else if !approx(act, exp) {
                    errors.push(format!(
                        "session/{tool}({}) défaut {} vs catalogue {}",
                        control.id,
                        fmt_num(act),
                        fmt_num(exp)
                    ));
                }
            } else if expected.is_some() && actual.is_none() {
                errors.push(format!(
                    "session/{tool}({}) défaut non résolu (attendu {:?})",
                    control.id, control.default_number
                ));
            }
        }
    }

    // Bornes : la session ne borne `size` que par le bas et retouch.rs borne
    // la taille à 1e6 au lieu du maximum catalogue de chaque outil.
    if settings_body.contains("number(\"size\", default_size).max(1.0)")
        && !settings_body.contains("number(\"size\", default_size).max(1.0).min(")
    {
        errors.push(
            "session/build_retouch_settings : `size` n'est pas plafonné à la borne max du catalogue (300 px pour les brosses/estampes, 500 px pour warp)"
                .to_string(),
        );
    }
    if settings_body.contains("number(\"size\", default_size).max(1.0)") {
        let warp_min = catalog
            .get("warp")
            .and_then(|t| t.control("size"))
            .and_then(|c| c.min)
            .unwrap_or(10.0);
        if warp_min > 1.0 {
            errors.push(format!(
                "session/build_retouch_settings : `size` plancher à 1.0 alors que warp exige un minimum de {} px",
                fmt_num(warp_min)
            ));
        }
    }
    let sanitize_marker =
        "fn sanitize_settings(mut settings: RetouchSettings) -> RetouchSettings {";
    if let Some(start) = retouch_rs.find(sanitize_marker) {
        let end = retouch_rs[start..]
            .find("\n}\n")
            .map(|i| start + i)
            .unwrap_or(retouch_rs.len());
        let sanitize = &retouch_rs[start..end];
        if sanitize.contains("settings.size.min(1.0e6)") {
            errors.push(
                "cœur/retouch.rs : sanitize_settings borne `size` à 1e6 au lieu des maxima catalogue (300/500 px)"
                    .to_string(),
            );
        }
        if sanitize.contains("else {\n        1.0\n    };")
            || sanitize.contains("settings.size >= 1.0")
        {
            errors.push(
                "cœur/retouch.rs : sanitize_settings plancher `size` à 1.0 au lieu du minimum catalogue de warp (10 px)"
                    .to_string(),
            );
        }
    }

    assert!(
        errors.is_empty(),
        "Écarts de parité outils de retouche :\n- {}",
        errors.join("\n- ")
    );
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
    let retouch_rs = read("core/imagin-core/src/retouch.rs");
    let session_rs = read("core/imagin-app/src/session.rs");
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
            "core/imagin-app/session.rs : build_retouch_settings spacing != {}..{} (défaut {})",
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
