//! Erreurs typées de l'adaptateur GPU.
//!
//! L'adaptateur distingue deux familles :
//!
//! - **indisponibilité** ([`GpuError::NoAdapter`], [`GpuError::DeviceRequest`]) :
//!   aucun adaptateur graphique exploitable (machine sans GPU, pilote absent,
//!   backend désactivé, appareil mobile sans contexte Vulkan/Metal/GLES). Côté
//!   hôte, c'est le signal attendu par l'intégrateur pour retomber sur
//!   `pixelity_render_cpu::CpuRenderer` ou `NullRenderer` ; sur Android en mode
//!   strict zéro-copie, le repli CPU est interdit et l'erreur typée remonte ;
//! - **capacité non prise en charge** ([`GpuError::UnsupportedFeature`],
//!   [`GpuError::UnsupportedBlendMode`], [`GpuError::UnsupportedProfile`]) :
//!   le GPU est fonctionnel mais le document utilise une fonctionnalité qui
//!   n'a pas encore de pipeline GPU : profil non sRGB, masque racine,
//!   réglages spatiaux (`adjustment-spatial` : clarté, netteté, débruitage,
//!   débanding, super-résolution locale) ou inversion du canal alpha
//!   (`adjustment-alpha`). Côté hôte, l'intégrateur peut revenir au rendu CPU
//!   pour cette frame ; sur Android en mode strict, l'erreur typée remonte
//!   sans repli CPU (le renderer GPU reste actif). Les calques
//!   texte/vecteur/stylés/effets, les groupes isolés, les 27 modes de fusion et
//!   les réglages ponctuels sont couverts côté GPU.

use std::fmt;

use pixelity_app::session::SessionError;

/// Erreur de l'adaptateur GPU.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GpuError {
    /// Aucun adaptateur compatible avec les backends demandés.
    NoAdapter {
        /// Détail lisible (backends demandés, erreur wgpu).
        detail: String,
    },
    /// L'adaptateur a été trouvé mais la création du périphérique a échoué.
    DeviceRequest {
        /// Détail lisible remonté par wgpu.
        detail: String,
    },
    /// Fonctionnalité de document non couverte par les pipelines GPU actuels.
    UnsupportedFeature {
        /// Identifiant stable de la fonctionnalité (ex. `root-mask`).
        feature: &'static str,
    },
    /// Mode de fusion hors catalogue (les 27 modes de `BlendMode::ALL` sont
    /// couverts par le shader de composition).
    UnsupportedBlendMode {
        /// Identifiant stable du mode (`BlendMode::id`).
        mode: String,
    },
    /// Profil colorimétrique non sRGB (les shaders composent en sRGB linéaire).
    UnsupportedProfile {
        /// Libellé du profil du document.
        profile: String,
    },
    /// Dimensions de sortie ou de texture au-delà des limites de l'adaptateur.
    InvalidDimensions {
        /// Largeur demandée.
        width: u32,
        /// Hauteur demandée.
        height: u32,
        /// Dimension maximale acceptée par l'adaptateur.
        max: u32,
    },
    /// Échec de lecture (map/poll) du tampon de sortie GPU.
    Readback {
        /// Détail lisible.
        detail: String,
    },
    /// Échec de création, configuration ou présentation d'une surface.
    Surface {
        /// Détail lisible.
        detail: String,
    },
}

impl GpuError {
    /// Code stable, destiné à `SessionError::code` et aux diagnostics.
    pub const fn code(&self) -> &'static str {
        match self {
            GpuError::NoAdapter { .. } | GpuError::DeviceRequest { .. } => "gpu_unavailable",
            GpuError::UnsupportedFeature { .. }
            | GpuError::UnsupportedBlendMode { .. }
            | GpuError::UnsupportedProfile { .. } => "gpu_unsupported",
            GpuError::InvalidDimensions { .. } => "gpu_dimensions",
            GpuError::Readback { .. } => "gpu_readback",
            GpuError::Surface { .. } => "gpu_surface",
        }
    }

    /// Vrai si l'erreur signifie que le GPU est indisponible sur la plateforme
    /// (côté hôte, l'intégrateur peut retomber sur le rendu CPU ; sur Android
    /// en mode strict, l'erreur est remontée sans repli).
    pub const fn is_unavailable(&self) -> bool {
        matches!(
            self,
            GpuError::NoAdapter { .. } | GpuError::DeviceRequest { .. }
        )
    }

    /// Convertit l'erreur vers l'erreur de port `SessionError`.
    pub fn to_session_error(&self) -> SessionError {
        SessionError {
            code: self.code().to_string(),
            message: self.to_string(),
            detail: Some(self.to_string()),
        }
    }
}

impl fmt::Display for GpuError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GpuError::NoAdapter { detail } => {
                write!(formatter, "aucun adaptateur GPU compatible : {detail}")
            }
            GpuError::DeviceRequest { detail } => {
                write!(
                    formatter,
                    "création du périphérique GPU impossible : {detail}"
                )
            }
            GpuError::UnsupportedFeature { feature } => {
                write!(
                    formatter,
                    "fonctionnalité GPU non prise en charge : {feature}"
                )
            }
            GpuError::UnsupportedBlendMode { mode } => {
                write!(formatter, "mode de fusion sans pipeline GPU : {mode}")
            }
            GpuError::UnsupportedProfile { profile } => {
                write!(
                    formatter,
                    "profil colorimétrique sans pipeline GPU : {profile}"
                )
            }
            GpuError::InvalidDimensions { width, height, max } => write!(
                formatter,
                "dimensions {width}×{height} au-delà de la limite GPU {max}"
            ),
            GpuError::Readback { detail } => {
                write!(formatter, "lecture du tampon GPU impossible : {detail}")
            }
            GpuError::Surface { detail } => {
                write!(
                    formatter,
                    "surface de présentation GPU indisponible : {detail}"
                )
            }
        }
    }
}

impl std::error::Error for GpuError {}

impl From<GpuError> for SessionError {
    fn from(error: GpuError) -> Self {
        error.to_session_error()
    }
}
