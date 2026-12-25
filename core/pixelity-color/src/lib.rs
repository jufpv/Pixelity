//! Pixelity — profils ICC, conversions et LUT 3D.
//!
//! Adaptateur colorimétrique de M5 : génération des profils ICC du catalogue
//! (`lcms2`) et conversions RGBA8 par transformée Little CMS entre profils.
//! Les conversions mathématiques pures (sans dépendance) restent dans
//! [`pixelity_core::color`] ; ce crate matérialise le port [`ColorEngine`] de
//! `pixelity-app`.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::fmt;

use lcms2::{
    CIExyY, CIExyYTRIPLE, ColorSpaceSignature, Flags, Intent, PixelFormat, Profile, ToneCurve,
    Transform,
};
use pixelity_app::ports::{ColorEngine, DecodedImage, IccProfile, PortResult};
use pixelity_app::session::SessionError;

pub use pixelity_core::ColorProfile;
/// Alias de profil utilisé par les appelants qui manipulent un identifiant.
pub use pixelity_core::ColorProfile as ProfileId;

/// Rôle de l'adaptateur, utile aux tests d'architecture et aux diagnostics.
pub const ROLE: &str = "gestion colorimétrique";

/// Version du contrat d'adaptateur.
pub const ADAPTER_VERSION: u32 = 1;

/// Erreur colorimétrique stable (code machine + message affichable).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColorError {
    /// Code stable (`invalid_length`, `icc_build`, `transform`…).
    pub code: &'static str,
    /// Message lisible.
    pub message: String,
}

impl ColorError {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    /// Code stable de l'erreur.
    pub fn code(&self) -> &'static str {
        self.code
    }
}

impl fmt::Display for ColorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.message, self.code)
    }
}

impl std::error::Error for ColorError {}

impl From<lcms2::Error> for ColorError {
    fn from(error: lcms2::Error) -> Self {
        Self::new("lcms", error.to_string())
    }
}

impl From<ColorError> for SessionError {
    fn from(error: ColorError) -> Self {
        SessionError {
            code: error.code.to_string(),
            message: error.message,
            detail: None,
        }
    }
}

const D65: CIExyY = CIExyY {
    x: 0.3127,
    y: 0.3290,
    Y: 1.0,
};

const D50: CIExyY = CIExyY {
    x: 0.34567,
    y: 0.35850,
    Y: 1.0,
};

const P3_PRIMARIES: CIExyYTRIPLE = CIExyYTRIPLE {
    Red: CIExyY {
        x: 0.680,
        y: 0.320,
        Y: 1.0,
    },
    Green: CIExyY {
        x: 0.265,
        y: 0.690,
        Y: 1.0,
    },
    Blue: CIExyY {
        x: 0.150,
        y: 0.060,
        Y: 1.0,
    },
};

const ADOBE_PRIMARIES: CIExyYTRIPLE = CIExyYTRIPLE {
    Red: CIExyY {
        x: 0.640,
        y: 0.330,
        Y: 1.0,
    },
    Green: CIExyY {
        x: 0.210,
        y: 0.710,
        Y: 1.0,
    },
    Blue: CIExyY {
        x: 0.150,
        y: 0.060,
        Y: 1.0,
    },
};

const PROPHOTO_PRIMARIES: CIExyYTRIPLE = CIExyYTRIPLE {
    Red: CIExyY {
        x: 0.7347,
        y: 0.2653,
        Y: 1.0,
    },
    Green: CIExyY {
        x: 0.1596,
        y: 0.8404,
        Y: 1.0,
    },
    Blue: CIExyY {
        x: 0.0366,
        y: 0.0001,
        Y: 1.0,
    },
};

fn srgb_tone_curve() -> Result<ToneCurve, ColorError> {
    // Transfert sRGB IEC 61966-2-1 (courbe paramétrique LCMS type 4).
    ToneCurve::new_parametric(4, &[2.4, 1.0 / 1.055, 0.055 / 1.055, 1.0 / 12.92, 0.04045])
        .map_err(|error| ColorError::new("curve", format!("courbe sRGB invalide : {error}")))
}

/// Construit le profil Little CMS associé à un profil du catalogue.
fn build_profile(profile: ColorProfile) -> Result<Profile, ColorError> {
    match profile {
        ColorProfile::Srgb => Ok(Profile::new_srgb()),
        ColorProfile::DisplayP3 => {
            let curve = srgb_tone_curve()?;
            Profile::new_rgb(&D65, &P3_PRIMARIES, &[&curve, &curve, &curve])
                .map_err(|error| ColorError::new("icc_build", format!("Display P3 : {error}")))
        }
        ColorProfile::AdobeRgb => {
            let curve = ToneCurve::new(563.0 / 256.0);
            Profile::new_rgb(&D65, &ADOBE_PRIMARIES, &[&curve, &curve, &curve])
                .map_err(|error| ColorError::new("icc_build", format!("Adobe RGB : {error}")))
        }
        ColorProfile::ProPhotoRgb => {
            let curve = ToneCurve::new(1.8);
            Profile::new_rgb(&D50, &PROPHOTO_PRIMARIES, &[&curve, &curve, &curve])
                .map_err(|error| ColorError::new("icc_build", format!("ProPhoto RGB : {error}")))
        }
        ColorProfile::Gray => {
            let curve = srgb_tone_curve()?;
            Profile::new_gray(&D65, &curve)
                .map_err(|error| ColorError::new("icc_build", format!("niveaux de gris : {error}")))
        }
    }
}

/// Génère les octets ICC valides d'un profil du catalogue.
///
/// - sRGB : profil natif Little CMS (`cmsCreate_sRGBProfile`) ;
/// - Display P3, Adobe RGB, ProPhoto RGB : primaires + courbe de transfert
///   (`cmsCreateRGBProfile`), adaptation Bradford vers le PCS D50 assurée par
///   Little CMS ;
/// - Niveaux de gris : profil Gray à blanc D65 et transfert sRGB.
///
/// Les octets renvoyés commencent par un en-tête ICC valide (signature `acsp`
/// à l'offset 36) et leur taille déclarée correspond à la taille réelle.
pub fn icc_bytes(profile: ColorProfile) -> Result<Vec<u8>, ColorError> {
    let lcms_profile = build_profile(profile)?;
    let bytes = lcms_profile
        .icc()
        .map_err(|error| ColorError::new("icc_save", format!("{error}")))?;
    if bytes.len() < 132 || bytes.get(36..40) != Some(b"acsp") {
        return Err(ColorError::new(
            "icc_invalid",
            "profil ICC sans signature acsp",
        ));
    }
    let declared = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
    if declared != bytes.len() {
        return Err(ColorError::new(
            "icc_invalid",
            format!(
                "taille ICC déclarée {declared} différente de {} octets",
                bytes.len()
            ),
        ));
    }
    Ok(bytes)
}

/// Relit un profils ICC arbitraire via Little CMS avec l'erreur typée
/// `icc_parse` en cas de données illisibles.
fn parse_icc_profile(icc: &[u8], role: &str) -> Result<Profile, ColorError> {
    Profile::new_icc(icc).map_err(|error| {
        ColorError::new("icc_parse", format!("profil ICC {role} invalide : {error}"))
    })
}

/// Valide qu'un tampon d'octets est un profil ICC relisible par Little CMS.
///
/// Renvoie `Ok(())` pour un profil valide et l'erreur typée `icc_parse` sinon.
pub fn validate_icc(icc: &[u8]) -> Result<(), ColorError> {
    parse_icc_profile(icc, "cible").map(|_| ())
}

/// Applique une transformée Little CMS RGBA8 en place en préservant l'alpha et
/// les pixels entièrement transparents.
fn transform_profiles_rgba8(
    pixels: &mut [u8],
    source: &Profile,
    destination: &Profile,
) -> Result<(), ColorError> {
    if pixels.len() % 4 != 0 {
        return Err(ColorError::new(
            "invalid_length",
            format!(
                "tampon RGBA de {} octets : multiple de 4 attendu",
                pixels.len()
            ),
        ));
    }
    if pixels.is_empty() {
        return Ok(());
    }
    let transform = Transform::new_flags(
        source,
        PixelFormat::RGBA_8,
        destination,
        PixelFormat::RGBA_8,
        Intent::RelativeColorimetric,
        Flags::COPY_ALPHA,
    )
    .map_err(|error| ColorError::new("transform", format!("création transformée : {error}")))?;
    let original = pixels.to_vec();
    transform.transform_in_place(pixels);
    for (index, pixel) in pixels.chunks_exact_mut(4).enumerate() {
        let source_alpha = original[index * 4 + 3];
        if source_alpha == 0 {
            // Un pixel invisible reste exactement inchangé (couleur comprise).
            pixel.copy_from_slice(&original[index * 4..index * 4 + 4]);
        } else {
            pixel[3] = source_alpha;
        }
    }
    Ok(())
}

/// Conversion pure utilisée pour le profil Gray (1 canal ICC) et comme
/// référence lorsqu'un des deux profils est Gray.
fn transform_gray_rgba8(pixels: &mut [u8], from: ColorProfile, to: ColorProfile) {
    for pixel in pixels.chunks_exact_mut(4) {
        if pixel[3] == 0 {
            continue;
        }
        let [r, g, b] = from.decode_rgb_to_linear_srgb(
            pixel[0] as f32 / 255.0,
            pixel[1] as f32 / 255.0,
            pixel[2] as f32 / 255.0,
        );
        let [or, og, ob] = to.encode_rgb_from_linear_srgb(r, g, b);
        pixel[0] = (or.clamp(0.0, 1.0) * 255.0).round() as u8;
        pixel[1] = (og.clamp(0.0, 1.0) * 255.0).round() as u8;
        pixel[2] = (ob.clamp(0.0, 1.0) * 255.0).round() as u8;
    }
}

/// Convertit un tampon RGBA8 (non prémultiplié) d'un profil vers un autre.
///
/// - vérifie que la longueur est un multiple de 4 ;
/// - un tampon vide est accepté sans erreur ;
/// - `from == to` est une identité exacte ;
/// - l'alpha est toujours préservé et les pixels transparents (`a == 0`) restent
///   inchangés ;
/// - Display P3, Adobe RGB et ProPhoto RGB passent par `lcms2::Transform`
///   (intention colorimétrique relative, copie d'alpha) ; Gray, profil à un
///   canal ICC, utilise la conversion pure de [`ColorProfile`].
pub fn transform_rgba8(
    pixels: &mut [u8],
    from: ColorProfile,
    to: ColorProfile,
) -> Result<(), ColorError> {
    if pixels.len() % 4 != 0 {
        return Err(ColorError::new(
            "invalid_length",
            format!(
                "tampon RGBA de {} octets : multiple de 4 attendu",
                pixels.len()
            ),
        ));
    }
    if pixels.is_empty() || from == to {
        return Ok(());
    }
    if from == ColorProfile::Gray || to == ColorProfile::Gray {
        transform_gray_rgba8(pixels, from, to);
        return Ok(());
    }
    let source = build_profile(from)?;
    let destination = build_profile(to)?;
    transform_profiles_rgba8(pixels, &source, &destination)
}

/// Variante non destructive de [`transform_rgba8`].
pub fn convert_rgba8(
    pixels: &[u8],
    from: ColorProfile,
    to: ColorProfile,
) -> Result<Vec<u8>, ColorError> {
    if pixels.len() % 4 != 0 {
        return Err(ColorError::new(
            "invalid_length",
            format!(
                "tampon RGBA de {} octets : multiple de 4 attendu",
                pixels.len()
            ),
        ));
    }
    let mut output = pixels.to_vec();
    transform_rgba8(&mut output, from, to)?;
    Ok(output)
}

/// Convertit un tampon RGBA8 (non prémultiplié) décrit par un profil ICC
/// arbitraire vers un profil du catalogue Pixelity.
///
/// L'alpha est préservé et les pixels transparents (`a == 0`) restent
/// strictement inchangés. Le profil source est validé par Little CMS ; un
/// ICC illisible renvoie l'erreur typée `icc_parse`.
pub fn convert_icc_rgba8(
    pixels: &[u8],
    source_icc: &[u8],
    to: ColorProfile,
) -> Result<Vec<u8>, ColorError> {
    if pixels.len() % 4 != 0 {
        return Err(ColorError::new(
            "invalid_length",
            format!(
                "tampon RGBA de {} octets : multiple de 4 attendu",
                pixels.len()
            ),
        ));
    }
    let mut output = pixels.to_vec();
    if output.is_empty() {
        return Ok(output);
    }
    let source = Profile::new_icc(source_icc).map_err(|error| {
        ColorError::new("icc_parse", format!("profil ICC source invalide : {error}"))
    })?;
    if to == ColorProfile::Gray {
        // Little CMS ne transforme pas directement RGBA vers un profil Gray :
        // on passe par sRGB puis la conversion pure du catalogue.
        transform_profiles_rgba8(&mut output, &source, &Profile::new_srgb())?;
        transform_gray_rgba8(&mut output, ColorProfile::Srgb, ColorProfile::Gray);
        return Ok(output);
    }
    let destination = build_profile(to)?;
    transform_profiles_rgba8(&mut output, &source, &destination)?;
    Ok(output)
}

/// Convertit un tampon RGBA8 (non prémultiplié) d'un profil du catalogue vers
/// un profil ICC cible arbitraire fourni en octets.
///
/// Le tampon est interprété dans le profil `from` du catalogue (espace de
/// travail sRGB pour un rendu Pixelity) puis converti vers l'ICC cible
/// (intention colorimétrique relative). L'alpha est toujours préservé et les
/// pixels transparents (`a == 0`) restent strictement inchangés.
///
/// - longueur non multiple de 4 : erreur typée `invalid_length` ;
/// - ICC cible illisible : erreur typée `icc_parse` (validé même pour un
///   tampon vide) ;
/// - le profil Gray du catalogue est d'abord décodé vers sRGB par la
///   conversion pure de référence avant la transformée Little CMS ;
/// - un tampon vide renvoie un tampon vide après validation de l'ICC.
pub fn convert_to_icc_rgba8(
    pixels: &[u8],
    from: ColorProfile,
    target_icc: &[u8],
) -> Result<Vec<u8>, ColorError> {
    if pixels.len() % 4 != 0 {
        return Err(ColorError::new(
            "invalid_length",
            format!(
                "tampon RGBA de {} octets : multiple de 4 attendu",
                pixels.len()
            ),
        ));
    }
    let destination = parse_icc_profile(target_icc, "cible")?;
    let mut output = pixels.to_vec();
    if output.is_empty() {
        return Ok(output);
    }
    if from == ColorProfile::Gray {
        // Little CMS ne transforme pas directement un profil Gray RGBA8 vers
        // un profil RGB : décodage pur Gray → sRGB puis transformée ICC.
        transform_gray_rgba8(&mut output, ColorProfile::Gray, ColorProfile::Srgb);
        let source = Profile::new_srgb();
        transform_profiles_rgba8(&mut output, &source, &destination)?;
        return Ok(output);
    }
    let source = build_profile(from)?;
    transform_profiles_rgba8(&mut output, &source, &destination)?;
    Ok(output)
}

/// Convertit un tampon RGBA8 (non prémultiplié) d'un profil ICC source
/// arbitraire vers un profil ICC cible arbitraire, tous deux fournis en
/// octets.
///
/// Même contrat que [`convert_to_icc_rgba8`] : alpha préservé, pixels
/// transparents inchangés, erreurs typées `invalid_length` et `icc_parse`
/// (les deux ICC sont validés même pour un tampon vide). Les profils Gray
/// (source ou cible) passent par la référence `ColorProfile::Gray` du
/// catalogue : source Gray → sRGB pur → ICC cible, ou ICC source → sRGB puis
/// sRGB → Gray pur.
pub fn convert_icc_to_icc_rgba8(
    pixels: &[u8],
    source_icc: &[u8],
    target_icc: &[u8],
) -> Result<Vec<u8>, ColorError> {
    if pixels.len() % 4 != 0 {
        return Err(ColorError::new(
            "invalid_length",
            format!(
                "tampon RGBA de {} octets : multiple de 4 attendu",
                pixels.len()
            ),
        ));
    }
    let source = parse_icc_profile(source_icc, "source")?;
    let destination = parse_icc_profile(target_icc, "cible")?;
    let mut output = pixels.to_vec();
    if output.is_empty() {
        return Ok(output);
    }
    let source_gray = source.color_space() == ColorSpaceSignature::GrayData;
    let target_gray = destination.color_space() == ColorSpaceSignature::GrayData;
    if source_gray || target_gray {
        if source_gray {
            transform_gray_rgba8(&mut output, ColorProfile::Gray, ColorProfile::Srgb);
        } else {
            let srgb = Profile::new_srgb();
            transform_profiles_rgba8(&mut output, &source, &srgb)?;
        }
        if target_gray {
            transform_gray_rgba8(&mut output, ColorProfile::Srgb, ColorProfile::Gray);
        } else {
            let srgb = Profile::new_srgb();
            transform_profiles_rgba8(&mut output, &srgb, &destination)?;
        }
        return Ok(output);
    }
    transform_profiles_rgba8(&mut output, &source, &destination)?;
    Ok(output)
}

/// Moteur colorimétrique Little CMS implémentant le port `ColorEngine`.
///
/// [`ColorEngine::transform`] interprète les pixels de `DecodedImage` comme du
/// **sRGB RGBA8 non prémultiplié** (espace de travail du catalogue) et les
/// convertit vers le profil ICC fourni (`IccProfile` = destination, intention
/// relative). L'alpha et les pixels transparents sont préservés.
#[derive(Clone, Copy, Debug, Default)]
pub struct LcmsColorEngine;

impl LcmsColorEngine {
    /// Construit le moteur.
    pub const fn new() -> Self {
        Self
    }
}

impl ColorEngine for LcmsColorEngine {
    fn transform(&self, image: &mut DecodedImage, profile: &IccProfile) -> PortResult<()> {
        let width = image.width as usize;
        let height = image.height as usize;
        let expected = width
            .checked_mul(height)
            .and_then(|pixels| pixels.checked_mul(4))
            .ok_or_else(|| SessionError::new("invalid_image", "dimensions d'image invalides"))?;
        if image.pixels.len() != expected {
            return Err(SessionError {
                code: "invalid_image".to_string(),
                message: format!(
                    "tampon de {} octets incompatible avec {width}×{height} RGBA8 ({expected} attendus)",
                    image.pixels.len()
                ),
                detail: None,
            });
        }
        if image.pixels.is_empty() {
            return Ok(());
        }
        let source = Profile::new_srgb();
        let destination = Profile::new_icc(&profile.bytes).map_err(|error| ColorError {
            code: "icc_parse",
            message: format!("profil ICC destination invalide : {error}"),
        })?;
        transform_profiles_rgba8(&mut image.pixels, &source, &destination)
            .map_err(SessionError::from)
    }
}
