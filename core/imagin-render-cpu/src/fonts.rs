//! Registre des polices embarquées (20 familles OFL 1.1) et chargement de
//! polices utilisateur, partagés entre `cosmic-text` (façonnage) et `swash`
//! (contours/rasterisation des glyphes).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};

use cosmic_text::fontdb::{Database, Source};
use cosmic_text::FontSystem;

/// Entrée d'alias : nom canonique réel dans `fontdb` et nom logique exposé.
#[derive(Clone, Debug)]
struct Alias {
    actual: String,
    logical: String,
}

struct RegistryInner {
    families: Vec<String>,
    aliases: BTreeMap<String, Alias>,
    fallback: Option<Alias>,
    face_count: usize,
    font_system: Mutex<FontSystem>,
}

/// Bibliothèque de polices chargées (polices OFL embarquées en M7).
#[derive(Clone)]
pub struct FontRegistry {
    inner: Arc<RegistryInner>,
}

impl fmt::Debug for FontRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FontRegistry")
            .field("families", &self.inner.families)
            .field("face_count", &self.inner.face_count)
            .finish()
    }
}

impl Default for FontRegistry {
    fn default() -> Self {
        Self {
            inner: Arc::new(RegistryInner {
                families: Vec::new(),
                aliases: BTreeMap::new(),
                fallback: None,
                face_count: 0,
                font_system: Mutex::new(FontSystem::new_with_locale_and_db(
                    "en-US".to_string(),
                    Database::new(),
                )),
            }),
        }
    }
}

/// Normalise un nom de famille : minuscules, sans espaces ni ponctuation.
fn normalize(name: &str) -> String {
    name.chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .map(|ch| ch.to_ascii_lowercase())
        .collect()
}

/// Polices embarquées : nom logique → octets TTF/OTF.
const BUNDLED_FONTS: &[(&str, &[u8])] = &[
    ("Inter", include_bytes!("../assets/fonts/Inter.ttf")),
    ("Roboto", include_bytes!("../assets/fonts/Roboto.ttf")),
    ("Open Sans", include_bytes!("../assets/fonts/OpenSans.ttf")),
    ("Lato", include_bytes!("../assets/fonts/Lato.ttf")),
    (
        "Montserrat",
        include_bytes!("../assets/fonts/Montserrat.ttf"),
    ),
    ("Poppins", include_bytes!("../assets/fonts/Poppins.ttf")),
    ("Nunito", include_bytes!("../assets/fonts/Nunito.ttf")),
    ("Raleway", include_bytes!("../assets/fonts/Raleway.ttf")),
    (
        "Merriweather",
        include_bytes!("../assets/fonts/Merriweather.ttf"),
    ),
    (
        "Playfair Display",
        include_bytes!("../assets/fonts/PlayfairDisplay.ttf"),
    ),
    (
        "Source Serif 4",
        include_bytes!("../assets/fonts/SourceSerif4.ttf"),
    ),
    (
        "Libre Baskerville",
        include_bytes!("../assets/fonts/LibreBaskerville.ttf"),
    ),
    (
        "JetBrains Mono",
        include_bytes!("../assets/fonts/JetBrainsMono.ttf"),
    ),
    ("Fira Code", include_bytes!("../assets/fonts/FiraCode.ttf")),
    (
        "IBM Plex Mono",
        include_bytes!("../assets/fonts/IBMPlexMono.ttf"),
    ),
    (
        "Space Grotesk",
        include_bytes!("../assets/fonts/SpaceGrotesk.ttf"),
    ),
    ("Work Sans", include_bytes!("../assets/fonts/WorkSans.ttf")),
    ("DM Sans", include_bytes!("../assets/fonts/DMSans.ttf")),
    ("Oswald", include_bytes!("../assets/fonts/Oswald.ttf")),
    (
        "Bebas Neue",
        include_bytes!("../assets/fonts/BebasNeue.ttf"),
    ),
];

impl FontRegistry {
    /// Registre des polices OFL embarquées avec l'application.
    pub fn bundled() -> &'static FontRegistry {
        static REGISTRY: OnceLock<FontRegistry> = OnceLock::new();
        REGISTRY.get_or_init(|| {
            let inputs = BUNDLED_FONTS
                .iter()
                .map(|(logical, bytes)| {
                    // `include_bytes!` donne une tranche statique : on évite
                    // toute copie en encapsulant la référence dans un `Vec`
                    // uniquement lors du chargement initial (une seule fois).
                    (
                        Some((*logical).to_string()),
                        LOGICAL_STEM_PLACEHOLDER.to_string(),
                        Arc::new(bytes.to_vec()),
                    )
                })
                .collect::<Vec<_>>();
            Self::build(inputs)
        })
    }

    /// Charge les polices d'un répertoire (tests, polices utilisateur).
    ///
    /// Scanne les fichiers `.ttf`/`.otf` du répertoire (non récursivement),
    /// déduit la famille réelle depuis les tables de la police (avec repli sur
    /// le nom de fichier sans extension) et ignore les fichiers illisibles ou
    /// invalides.
    pub fn from_dir(dir: &Path) -> Self {
        let Ok(read_dir) = std::fs::read_dir(dir) else {
            return Self::default();
        };
        let mut paths = read_dir
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.is_file())
            .filter(|path| {
                path.extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| {
                        ext.eq_ignore_ascii_case("ttf") || ext.eq_ignore_ascii_case("otf")
                    })
            })
            .collect::<Vec<_>>();
        paths.sort();

        let mut inputs = Vec::new();
        for path in paths {
            let stem = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or("Sans")
                .to_string();
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            inputs.push((None, stem, Arc::new(bytes)));
        }
        Self::build(inputs)
    }

    /// Nombre de familles distinctes disponibles.
    pub fn count(&self) -> usize {
        self.inner.families.len()
    }

    /// Noms des familles disponibles, triés lexicographiquement.
    pub fn family_names(&self) -> Vec<String> {
        self.inner.families.clone()
    }

    /// Vrai si la famille (ou un alias sans casse/espaces) est connue.
    pub fn has_family(&self, name: &str) -> bool {
        self.inner.aliases.contains_key(&normalize(name))
    }

    /// Nom logique canonique résolu pour `name` (repli sur `Inter` si inconnu).
    pub fn resolve_family(&self, name: &str) -> String {
        self.resolve_alias(name)
            .map_or_else(|| "Inter".to_string(), |alias| alias.logical.clone())
    }

    /// Nom réel de la famille tel que stocké dans `fontdb` (usage interne).
    pub(crate) fn resolve_actual(&self, name: &str) -> String {
        self.resolve_alias(name)
            .or_else(|| self.inner.fallback.clone())
            .map_or_else(|| "Inter".to_string(), |alias| alias.actual)
    }

    /// Exécute une closure avec le `FontSystem` cosmic-text du registre.
    pub(crate) fn with_font_system<R>(&self, f: impl FnOnce(&mut FontSystem) -> R) -> R {
        let mut guard = self
            .inner
            .font_system
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        f(&mut guard)
    }

    fn resolve_alias(&self, name: &str) -> Option<Alias> {
        self.inner.aliases.get(&normalize(name)).cloned()
    }

    fn build(inputs: Vec<(Option<String>, String, Arc<Vec<u8>>)>) -> Self {
        let mut db = Database::new();
        let mut families = BTreeSet::new();
        let mut aliases: BTreeMap<String, Alias> = BTreeMap::new();
        let mut first_alias: Option<Alias> = None;
        let mut face_count = 0usize;

        for (logical_opt, stem, data) in inputs {
            let source_data: Arc<dyn AsRef<[u8]> + Send + Sync> = data;
            let ids = db.load_font_source(Source::Binary(source_data));
            for id in ids {
                let Some(face) = db.face(id) else {
                    continue;
                };
                let actual = face
                    .families
                    .first()
                    .map(|(name, _)| name.clone())
                    .filter(|name| !name.trim().is_empty())
                    .unwrap_or_else(|| logical_opt.clone().unwrap_or_else(|| stem.clone()));
                let logical = logical_opt.clone().unwrap_or_else(|| actual.clone());
                face_count += 1;
                families.insert(logical.clone());
                let alias = Alias { actual, logical };
                if first_alias.is_none() {
                    first_alias = Some(alias.clone());
                }
                for key in [
                    normalize(&alias.logical),
                    normalize(&alias.actual),
                    normalize(&stem),
                ] {
                    if !key.is_empty() {
                        aliases.entry(key).or_insert_with(|| alias.clone());
                    }
                }
            }
        }

        let fallback = aliases.get("inter").cloned().or(first_alias);
        let families = families.into_iter().collect::<Vec<_>>();
        let font_system = FontSystem::new_with_locale_and_db("en-US".to_string(), db);

        Self {
            inner: Arc::new(RegistryInner {
                families,
                aliases,
                fallback,
                face_count,
                font_system: Mutex::new(font_system),
            }),
        }
    }
}

/// Marqueur factice pour les polices embarquées (le nom de fichier n'est pas
/// utilisé comme alias secondaire).
const LOGICAL_STEM_PLACEHOLDER: &str = "";
