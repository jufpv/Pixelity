//! Garde-fou d'architecture : les règles de dépendance entre crates sont
//! vérifiées sur les manifestes Cargo, sans dépendance externe.
//!
//! Ces règles matérialisent l'architecture hexagonale de `docs/ARCHITECTURE.md` :
//! le domaine ne dépend de rien, les cas d'usage ne dépendent que du domaine, les
//! adaptateurs ne connaissent jamais le pont Flutter et le pont ne connaît que
//! les cas d'usage et le domaine.

use std::path::{Path, PathBuf};

/// Racine du workspace Cargo (`core/`).
fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("le crate pixelity-app vit dans le workspace")
        .to_path_buf()
}

/// Dépendances déclarées dans `[dependencies]` d'une crate du workspace.
///
/// Analyse volontairement minimaliste : les manifestes du projet n'utilisent que
/// la forme `nom = { ... }` ou une table `[dependencies.nom]`.
fn dependencies(crate_name: &str) -> Vec<String> {
    let manifest = std::fs::read_to_string(workspace_root().join(crate_name).join("Cargo.toml"))
        .unwrap_or_else(|error| panic!("manifeste de {crate_name} illisible : {error}"));
    parse_dependencies(&manifest)
}

fn parse_dependencies(manifest: &str) -> Vec<String> {
    let mut dependencies = Vec::new();
    let mut section = String::new();
    for raw in manifest.lines() {
        let line = raw.trim();
        if let Some(header) = line
            .strip_prefix('[')
            .and_then(|text| text.strip_suffix(']'))
        {
            section = header.trim().to_string();
            if let Some(name) = section.strip_prefix("dependencies.") {
                dependencies.push(name.trim().to_string());
            }
            continue;
        }
        if section == "dependencies" && !line.is_empty() && !line.starts_with('#') {
            if let Some((name, _)) = line.split_once('=') {
                dependencies.push(name.trim().to_string());
            }
        }
    }
    dependencies.sort();
    dependencies.dedup();
    dependencies
}

/// Crates d'adaptation (rendu, E/S, couleur, ML).
const ADAPTERS: [&str; 5] = [
    "pixelity-render-cpu",
    "pixelity-render-gpu",
    "pixelity-io",
    "pixelity-color",
    "pixelity-ml",
];

/// Bibliothèques tierces autorisées dans les adaptateurs (licences permissives
/// validées par `cargo deny`, aucune dépendance au pont Flutter ni au domaine
/// d'un adaptateur voisin).
const ADAPTER_LIBRARIES: [&str; 23] = [
    "bytemuck",
    "cosmic-text",
    "crc32fast",
    "flate2",
    "heif-oxide",
    "i_overlay",
    "image",
    "kamadak-exif",
    "lcms2",
    "lyon",
    "png",
    "pollster",
    "rayon",
    "roxmltree",
    "serde",
    "serde_json",
    "sha2",
    "swash",
    "tempfile",
    "tiny-skia",
    "wgpu",
    "zip",
    "zune-image",
];

#[test]
fn le_parseur_lit_les_manifestes_reels() {
    assert_eq!(
        parse_dependencies("[package]\nname = \"x\"\n"),
        Vec::<String>::new()
    );
    assert_eq!(
        parse_dependencies("[dependencies]\npixelity-core = { workspace = true }\n"),
        ["pixelity-core"]
    );
    assert_eq!(
        parse_dependencies("[dependencies.pixelity-core]\npath = \"../pixelity-core\"\n"),
        ["pixelity-core"]
    );
}

#[test]
fn le_domaine_ne_depend_de_rien() {
    assert!(
        dependencies("pixelity-core").is_empty(),
        "pixelity-core doit rester sans dépendance : {:?}",
        dependencies("pixelity-core")
    );
    let manifest =
        std::fs::read_to_string(workspace_root().join("pixelity-core").join("Cargo.toml"))
            .expect("manifeste pixelity-core");
    assert!(
        !manifest.contains("[build-dependencies]"),
        "pixelity-core ne doit pas avoir de build.rs"
    );
    assert!(
        !manifest.contains("dev-dependencies"),
        "pixelity-core ne doit pas dépendre de crates externes, même en test"
    );
}

#[test]
fn les_cas_d_usage_ne_dependent_que_du_domaine() {
    assert_eq!(dependencies("pixelity-app"), ["pixelity-core"]);
}

#[test]
fn aucun_adaptateur_ne_depend_du_pont_ffi() {
    for adapter in ADAPTERS {
        let dependencies = dependencies(adapter);
        assert!(
            !dependencies
                .iter()
                .any(|dependency| dependency == "pixelity-ffi"),
            "{adapter} ne doit pas dépendre de pixelity-ffi : {dependencies:?}"
        );
        assert!(
            !dependencies
                .iter()
                .any(|dependency| dependency == "flutter_rust_bridge"),
            "{adapter} ne doit pas dépendre du pont Flutter"
        );
    }
}

#[test]
fn les_adaptateurs_ne_dependent_que_du_domaine_des_cas_d_usage_et_de_leurs_bibliotheques() {
    let autorisees = ["pixelity-core", "pixelity-app"];
    for adapter in ADAPTERS {
        for dependency in dependencies(adapter) {
            assert!(
                autorisees.contains(&dependency.as_str())
                    || ADAPTERS.contains(&dependency.as_str())
                    || ADAPTER_LIBRARIES.contains(&dependency.as_str()),
                "{adapter} dépend de {dependency}, hors du périmètre des adaptateurs"
            );
        }
    }
}

#[test]
fn le_pont_ne_depend_que_du_domaine_des_cas_d_usage_des_adaptateurs_et_de_frb() {
    let dependencies = dependencies("pixelity-ffi");
    for dependency in &dependencies {
        assert!(
            [
                "flutter_rust_bridge",
                "pixelity-app",
                "pixelity-color",
                "pixelity-core",
                "pixelity-io",
                "pixelity-render-cpu",
                "pixelity-render-gpu"
            ]
            .contains(&dependency.as_str()),
            "pixelity-ffi ne doit pas dépendre de {dependency} : {dependencies:?}"
        );
    }
    assert!(dependencies.iter().any(|item| item == "pixelity-app"));
    assert!(dependencies.iter().any(|item| item == "pixelity-core"));
    assert!(dependencies.iter().any(|item| item == "pixelity-io"));
    assert!(dependencies
        .iter()
        .any(|item| item == "pixelity-render-cpu"));
}

#[test]
fn les_mesures_ne_dependent_pas_du_pont_ni_des_adaptateurs() {
    let dependencies = dependencies("pixelity-bench");
    assert!(dependencies.iter().any(|item| item == "pixelity-app"));
    assert!(dependencies.iter().any(|item| item == "pixelity-core"));
    for dependency in &dependencies {
        assert!(
            !["pixelity-ffi", "flutter_rust_bridge"].contains(&dependency.as_str()),
            "pixelity-bench ne doit pas dépendre de {dependency}"
        );
        assert!(
            !ADAPTERS.contains(&dependency.as_str()),
            "pixelity-bench ne doit pas dépendre de {dependency}"
        );
    }
}

#[test]
fn le_workspace_declare_toutes_les_crates() {
    let manifest =
        std::fs::read_to_string(workspace_root().join("Cargo.toml")).expect("manifeste workspace");
    for crate_name in [
        "pixelity-core",
        "pixelity-app",
        "pixelity-render-cpu",
        "pixelity-render-gpu",
        "pixelity-io",
        "pixelity-color",
        "pixelity-ml",
        "pixelity-ffi",
        "pixelity-bench",
    ] {
        assert!(
            manifest.contains(&format!("\"{crate_name}\"")),
            "{crate_name} doit figurer dans les membres du workspace"
        );
    }
}
