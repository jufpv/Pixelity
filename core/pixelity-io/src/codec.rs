//! Codecs d'images, EXIF, orientation et ICC (M6).
//!
//! Contrat public consommé par le pont FFI. L'implémentation réelle est livrée
//! par l'adaptateur (`image`, `heif-oxide`, `kamadak-exif`, `flate2`).
//!
//! Limites documentées de M6 :
//! - l'encodage HEIC/HEIF n'est pas livré (aucun encodeur HEVC pur Rust) et
//!   renvoie l'erreur typée `unsupported_format` ;
//! - `keep_metadata` contrôle l'injection de l'ICC fourni par
//!   [`encode_image_with_icc`] dans PNG (`iCCP`), JPEG (`APP2 ICC_PROFILE`),
//!   WebP (`VP8X` + `ICCP`) et TIFF (tag `34675` `InterColorProfile`) ; EXIF
//!   n'est pas réinjecté ;
//! - l'encodeur WebP de `image` 0.25.8 est sans perte uniquement (`quality` est
//!   ignorée pour WebP) ;
//! - les profils ICC sont extraits et étiquetés, sans conversion colorimétrique
//!   implicite à ce stade (le profil reste disponible dans `icc_profile`).
//! - les dimensions d'image sont bornées avant tout décodage (voir
//!   [`MAX_IMAGE_PIXELS`] et [`MAX_IMAGE_DIMENSION`]) ; un dépassement renvoie
//!   l'erreur typée `image_too_large` sans allouer de tampon de pixels.

use std::io::{Cursor, Read, Write};

use exif::{In, Tag, Value};
use image::ImageEncoder;

use crate::{IoError, IoResult};

/// Nombre maximal de pixels accepté pour une image décodée ou encodée.
pub const MAX_IMAGE_PIXELS: u64 = 100_000_000;
/// Dimension maximale (largeur ou hauteur) acceptée pour une image.
pub const MAX_IMAGE_DIMENSION: u32 = 32_768;

fn validate_image_dimensions(width: u32, height: u32) -> IoResult<()> {
    if width == 0 || height == 0 {
        return Err(IoError::new("invalid_image", "Dimensions d'image nulles."));
    }
    if width > MAX_IMAGE_DIMENSION || height > MAX_IMAGE_DIMENSION {
        return Err(IoError::new(
            "image_too_large",
            format!(
                "Dimensions d'image {width}×{height} supérieures à la limite {MAX_IMAGE_DIMENSION} par côté."
            ),
        ));
    }
    let pixels = u64::from(width) * u64::from(height);
    if pixels > MAX_IMAGE_PIXELS {
        return Err(IoError::new(
            "image_too_large",
            format!("Image de {pixels} pixels supérieure à la limite {MAX_IMAGE_PIXELS}."),
        ));
    }
    Ok(())
}

/// Format d'image reconnu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ImageFormat {
    /// PNG.
    Png,
    /// JPEG.
    Jpeg,
    /// WebP.
    WebP,
    /// TIFF.
    Tiff,
    /// HEIC/HEIF.
    Heic,
}

impl ImageFormat {
    /// Extension canonique sans point.
    pub fn extension(self) -> &'static str {
        match self {
            ImageFormat::Png => "png",
            ImageFormat::Jpeg => "jpg",
            ImageFormat::WebP => "webp",
            ImageFormat::Tiff => "tif",
            ImageFormat::Heic => "heic",
        }
    }

    /// Type MIME canonique.
    pub fn mime(self) -> &'static str {
        match self {
            ImageFormat::Png => "image/png",
            ImageFormat::Jpeg => "image/jpeg",
            ImageFormat::WebP => "image/webp",
            ImageFormat::Tiff => "image/tiff",
            ImageFormat::Heic => "image/heic",
        }
    }

    /// Parse un format depuis un nom de format ou une extension.
    pub fn parse(value: &str) -> Option<Self> {
        match value
            .trim()
            .trim_start_matches('.')
            .to_ascii_lowercase()
            .as_str()
        {
            "png" => Some(ImageFormat::Png),
            "jpg" | "jpeg" => Some(ImageFormat::Jpeg),
            "webp" => Some(ImageFormat::WebP),
            "tif" | "tiff" => Some(ImageFormat::Tiff),
            "heic" | "heif" => Some(ImageFormat::Heic),
            _ => None,
        }
    }
}

/// Métadonnées extraites d'une image.
#[derive(Clone, Debug, PartialEq)]
pub struct ImageMetadata {
    /// Format détecté.
    pub format: ImageFormat,
    /// Largeur après application de l'orientation EXIF.
    pub width: u32,
    /// Hauteur après application de l'orientation EXIF.
    pub height: u32,
    /// Orientation EXIF d'origine (`1..=8`, 1 par défaut).
    pub orientation: u16,
    /// Résolution en points par pouce, si déclarée.
    pub resolution_dpi: Option<f32>,
    /// Libellé de profil colorimétrique reconnu (`sRGB`, `Display P3`…).
    pub color_space: Option<String>,
    /// Octets bruts du profil ICC éventuellement embarqué.
    pub icc_profile: Option<Vec<u8>>,
    /// Entrées EXIF lisibles (`tag: valeur`), triées.
    pub exif: Vec<(String, String)>,
}

/// Image décodée en RGBA8 non prémultiplié, orientation déjà appliquée.
#[derive(Clone, Debug, PartialEq)]
pub struct DecodedImage {
    /// Largeur (après orientation).
    pub width: u32,
    /// Hauteur (après orientation).
    pub height: u32,
    /// Pixels RGBA8 ligne par ligne.
    pub pixels: Vec<u8>,
    /// Métadonnées (dimensions cohérentes avec l'orientation appliquée).
    pub metadata: ImageMetadata,
}

/// Options d'encodage.
#[derive(Clone, Debug, PartialEq)]
pub struct EncodeOptions {
    /// Format de sortie.
    pub format: ImageFormat,
    /// Qualité `[0, 1]` pour les formats lossy (JPEG/WebP).
    pub quality: f32,
    /// Conserver les métadonnées (EXIF/ICC) si disponibles.
    pub keep_metadata: bool,
    /// Conserver la transparence ; sinon composer sur blanc.
    pub transparent: bool,
}

impl Default for EncodeOptions {
    fn default() -> Self {
        Self {
            format: ImageFormat::Png,
            quality: 0.9,
            keep_metadata: true,
            transparent: true,
        }
    }
}

/// Détecte le format à partir des octets magiques.
pub fn detect_format(bytes: &[u8]) -> Option<ImageFormat> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(ImageFormat::Png);
    }
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return Some(ImageFormat::Jpeg);
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some(ImageFormat::WebP);
    }
    if bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*") {
        return Some(ImageFormat::Tiff);
    }
    if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
        let size = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
        let box_end = size.max(8).min(bytes.len());
        // Marque majeure puis marques compatibles dans la boîte `ftyp`.
        let mut pos = 8;
        while pos + 4 <= box_end {
            let brand = &bytes[pos..pos + 4];
            if matches!(
                brand,
                b"heic" | b"heix" | b"hevc" | b"hevx" | b"mif1" | b"msf1" | b"heim" | b"heis"
            ) {
                return Some(ImageFormat::Heic);
            }
            pos += 4;
        }
    }
    None
}

/// Décode une image (orientation EXIF appliquée, EXIF/ICC extraits).
pub fn decode_image(bytes: &[u8]) -> IoResult<DecodedImage> {
    let format = detect_format(bytes).ok_or_else(|| {
        IoError::new(
            "unsupported_format",
            "Format d'image non reconnu (signature absente ou inconnue).",
        )
    })?;

    let raw = match format {
        ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Tiff => {
            decode_standard(bytes, format)?
        }
        ImageFormat::Heic => decode_heic(bytes)?,
    };

    let parsed_exif = read_exif(bytes);
    let orientation = parsed_exif.as_ref().map(extract_orientation).unwrap_or(1);
    let (width, height, pixels) =
        apply_orientation(&raw.pixels, raw.width, raw.height, orientation)?;

    let (resolution_dpi, exif_entries) = extract_exif_metadata(parsed_exif.as_ref());
    let icc_profile = extract_icc(bytes, format).filter(|bytes| !bytes.is_empty());
    let color_space = icc_profile.as_deref().and_then(identify_icc_profile);

    let metadata = ImageMetadata {
        format,
        width,
        height,
        orientation,
        resolution_dpi,
        color_space,
        icc_profile,
        exif: exif_entries,
    };

    Ok(DecodedImage {
        width,
        height,
        pixels,
        metadata,
    })
}

/// Lit uniquement les métadonnées d'une image.
pub fn metadata(bytes: &[u8]) -> IoResult<ImageMetadata> {
    let format = detect_format(bytes).ok_or_else(|| {
        IoError::new(
            "unsupported_format",
            "Format d'image non reconnu (signature absente ou inconnue).",
        )
    })?;

    let (raw_width, raw_height) = match format {
        ImageFormat::Heic => {
            let meta = heif_oxide::read_metadata(bytes).map_err(|error| {
                IoError::new(
                    "invalid_image",
                    format!("Métadonnées HEIC illisibles : {error}"),
                )
            })?;
            validate_image_dimensions(meta.width, meta.height)?;
            (meta.width, meta.height)
        }
        _ => {
            let (width, height) = read_dimensions(bytes, format)?;
            validate_image_dimensions(width, height)?;
            (width, height)
        }
    };

    let parsed_exif = read_exif(bytes);
    let orientation = parsed_exif.as_ref().map(extract_orientation).unwrap_or(1);
    let (width, height) = oriented_dimensions(raw_width, raw_height, orientation);
    let (resolution_dpi, exif_entries) = extract_exif_metadata(parsed_exif.as_ref());
    let icc_profile = extract_icc(bytes, format).filter(|bytes| !bytes.is_empty());
    let color_space = icc_profile.as_deref().and_then(identify_icc_profile);

    Ok(ImageMetadata {
        format,
        width,
        height,
        orientation,
        resolution_dpi,
        color_space,
        icc_profile,
        exif: exif_entries,
    })
}

/// Encode une frame RGBA8 dans le format demandé.
pub fn encode_image(
    width: u32,
    height: u32,
    pixels: &[u8],
    options: &EncodeOptions,
) -> IoResult<Vec<u8>> {
    encode_image_with_icc(width, height, pixels, options, None)
}

/// Encode une image et embarque `icc_profile` lorsque `options.keep_metadata`
/// est vrai.
///
/// L'ICC est injecté dans un chunk PNG `iCCP`, des segments JPEG `APP2`
/// `ICC_PROFILE`, un chunk WebP `ICCP` précédé d'un en-tête `VP8X` ou le tag
/// TIFF `34675` (`InterColorProfile`) ; les formats sans support d'injection
/// ici ignorent le profil sans échouer.
pub fn encode_image_with_icc(
    width: u32,
    height: u32,
    pixels: &[u8],
    options: &EncodeOptions,
    icc_profile: Option<&[u8]>,
) -> IoResult<Vec<u8>> {
    if width == 0 || height == 0 {
        return Err(IoError::new(
            "invalid_image",
            format!("Dimensions d'image invalides : {width}×{height}."),
        ));
    }
    validate_image_dimensions(width, height)?;
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| IoError::new("invalid_image", "Dimensions d'image débordantes."))?;
    if pixels.len() != expected {
        return Err(IoError::new(
            "invalid_image",
            format!(
                "Tampon RGBA8 de {} octets incompatible avec {width}×{height} ({expected} attendus).",
                pixels.len()
            ),
        ));
    }

    match options.format {
        ImageFormat::Png => {
            let buffer = if options.transparent {
                pixels.to_vec()
            } else {
                composite_on_white_rgba(pixels)
            };
            let mut out = Vec::new();
            image::codecs::png::PngEncoder::new(&mut out)
                .write_image(&buffer, width, height, image::ExtendedColorType::Rgba8)
                .map_err(|error| {
                    IoError::new("encode_failed", format!("Échec d'encodage PNG : {error}"))
                })?;
            if options.keep_metadata {
                if let Some(icc) = icc_profile.filter(|bytes| !bytes.is_empty()) {
                    out = inject_png_icc(out, icc)?;
                }
            }
            Ok(out)
        }
        ImageFormat::Jpeg => {
            // JPEG n'a pas de canal alpha : composition systématique sur blanc.
            let rgb = composite_on_white_rgb(pixels);
            let quality = normalized_jpeg_quality(options.quality);
            let mut out = Vec::new();
            let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality);
            encoder
                .encode(&rgb, width, height, image::ExtendedColorType::Rgb8)
                .map_err(|error| {
                    IoError::new("encode_failed", format!("Échec d'encodage JPEG : {error}"))
                })?;
            if options.keep_metadata {
                if let Some(icc) = icc_profile.filter(|bytes| !bytes.is_empty()) {
                    out = inject_jpeg_icc(out, icc)?;
                }
            }
            Ok(out)
        }
        ImageFormat::WebP => {
            // L'encodeur WebP de `image` 0.25.8 est sans perte uniquement.
            let mut out = Vec::new();
            let has_alpha =
                options.transparent && pixels.chunks_exact(4).any(|pixel| pixel[3] < 255);
            if options.transparent {
                image::codecs::webp::WebPEncoder::new_lossless(&mut out)
                    .encode(pixels, width, height, image::ExtendedColorType::Rgba8)
                    .map_err(|error| {
                        IoError::new("encode_failed", format!("Échec d'encodage WebP : {error}"))
                    })?;
            } else {
                let rgb = composite_on_white_rgb(pixels);
                image::codecs::webp::WebPEncoder::new_lossless(&mut out)
                    .encode(&rgb, width, height, image::ExtendedColorType::Rgb8)
                    .map_err(|error| {
                        IoError::new("encode_failed", format!("Échec d'encodage WebP : {error}"))
                    })?;
            }
            if options.keep_metadata {
                if let Some(icc) = icc_profile.filter(|bytes| !bytes.is_empty()) {
                    out = inject_webp_icc(out, icc, width, height, has_alpha)?;
                }
            }
            Ok(out)
        }
        ImageFormat::Tiff => {
            let mut cursor = Cursor::new(Vec::new());
            let encoder = image::codecs::tiff::TiffEncoder::new(&mut cursor);
            if options.transparent {
                encoder
                    .encode(pixels, width, height, image::ExtendedColorType::Rgba8)
                    .map_err(|error| {
                        IoError::new("encode_failed", format!("Échec d'encodage TIFF : {error}"))
                    })?;
            } else {
                let rgb = composite_on_white_rgb(pixels);
                encoder
                    .encode(&rgb, width, height, image::ExtendedColorType::Rgb8)
                    .map_err(|error| {
                        IoError::new("encode_failed", format!("Échec d'encodage TIFF : {error}"))
                    })?;
            }
            let out = cursor.into_inner();
            if options.keep_metadata {
                if let Some(icc) = icc_profile.filter(|bytes| !bytes.is_empty()) {
                    return inject_tiff_icc(out, icc);
                }
            }
            Ok(out)
        }
        ImageFormat::Heic => Err(IoError::new(
            "unsupported_format",
            "Encodage HEIC/HEIF non pris en charge en M6.",
        )),
    }
}

fn png_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 12);
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut hasher = crc32fast::Hasher::new();
    hasher.update(kind);
    hasher.update(data);
    out.extend_from_slice(&hasher.finalize().to_be_bytes());
    out
}

fn inject_png_icc(png: Vec<u8>, profile: &[u8]) -> IoResult<Vec<u8>> {
    if png.len() < 33 || !png.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err(IoError::new("encode_failed", "PNG encodé invalide."));
    }
    let ihdr_len = u32::from_be_bytes([png[8], png[9], png[10], png[11]]) as usize;
    let insert_at = 8usize
        .checked_add(12)
        .and_then(|value| value.checked_add(ihdr_len))
        .filter(|value| *value <= png.len())
        .ok_or_else(|| IoError::new("encode_failed", "Chunk IHDR PNG incohérent."))?;
    let mut compressor =
        flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    compressor
        .write_all(profile)
        .map_err(|error| IoError::new("encode_failed", format!("Compression ICC : {error}")))?;
    let compressed = compressor
        .finish()
        .map_err(|error| IoError::new("encode_failed", format!("Compression ICC : {error}")))?;
    let mut data = b"Pixelity ICC Profile\0\0".to_vec();
    data.extend_from_slice(&compressed);
    let chunk = png_chunk(b"iCCP", &data);
    let mut out = Vec::with_capacity(png.len() + chunk.len());
    out.extend_from_slice(&png[..insert_at]);
    out.extend_from_slice(&chunk);
    out.extend_from_slice(&png[insert_at..]);
    Ok(out)
}

fn inject_jpeg_icc(jpeg: Vec<u8>, profile: &[u8]) -> IoResult<Vec<u8>> {
    if jpeg.len() < 2 || jpeg[0] != 0xFF || jpeg[1] != 0xD8 {
        return Err(IoError::new("encode_failed", "JPEG encodé invalide."));
    }
    const MAX_CHUNK: usize = 65_519;
    let parts = profile.len().div_ceil(MAX_CHUNK);
    if parts == 0 || parts > 255 {
        return Err(IoError::new(
            "encode_failed",
            format!("Profil ICC trop volumineux pour JPEG ({})", profile.len()),
        ));
    }
    let mut out = Vec::with_capacity(jpeg.len() + profile.len() + parts * 20);
    out.extend_from_slice(&jpeg[..2]);
    for (index, chunk) in profile.chunks(MAX_CHUNK).enumerate() {
        let mut payload = b"ICC_PROFILE\0".to_vec();
        payload.push((index + 1) as u8);
        payload.push(parts as u8);
        payload.extend_from_slice(chunk);
        out.push(0xFF);
        out.push(0xE2);
        out.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
        out.extend_from_slice(&payload);
    }
    out.extend_from_slice(&jpeg[2..]);
    Ok(out)
}

fn webp_chunk(fourcc: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 9);
    out.extend_from_slice(fourcc);
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(data);
    if data.len() & 1 == 1 {
        out.push(0);
    }
    out
}

fn inject_webp_icc(
    webp: Vec<u8>,
    profile: &[u8],
    width: u32,
    height: u32,
    has_alpha: bool,
) -> IoResult<Vec<u8>> {
    if webp.len() < 12 || &webp[0..4] != b"RIFF" || &webp[8..12] != b"WEBP" {
        return Err(IoError::new("encode_failed", "WebP encodé invalide."));
    }
    let mut position = 12usize;
    let mut flags = if has_alpha { 0x10u8 } else { 0u8 };
    let mut canvas_width = width.saturating_sub(1);
    let mut canvas_height = height.saturating_sub(1);
    let mut preserved: Vec<Vec<u8>> = Vec::new();
    while position + 8 <= webp.len() {
        let fourcc = &webp[position..position + 4];
        let size = u32::from_le_bytes(
            webp[position + 4..position + 8]
                .try_into()
                .unwrap_or([0; 4]),
        ) as usize;
        let data_start = position + 8;
        let data_end = data_start
            .checked_add(size)
            .filter(|end| *end <= webp.len())
            .ok_or_else(|| IoError::new("encode_failed", "Chunk WebP tronqué."))?;
        let padded_end = (data_end + (size & 1)).min(webp.len());
        if fourcc == b"VP8X" && size >= 10 {
            let data = &webp[data_start..data_end];
            flags = data[0] | 0x20;
            canvas_width = u32::from_le_bytes([data[4], data[5], data[6], 0]);
            canvas_height = u32::from_le_bytes([data[7], data[8], data[9], 0]);
        } else if fourcc != b"ICCP" {
            preserved.push(webp[position..padded_end].to_vec());
        }
        position = padded_end;
    }
    let mut vp8x = vec![flags, 0, 0, 0];
    vp8x.extend_from_slice(&canvas_width.to_le_bytes()[..3]);
    vp8x.extend_from_slice(&canvas_height.to_le_bytes()[..3]);
    let mut body = Vec::new();
    body.extend_from_slice(b"WEBP");
    body.extend_from_slice(&webp_chunk(b"VP8X", &vp8x));
    body.extend_from_slice(&webp_chunk(b"ICCP", profile));
    for chunk in preserved {
        body.extend_from_slice(&chunk);
    }
    let mut out = Vec::with_capacity(body.len() + 8);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    Ok(out)
}

/// Ajoute le tag TIFF 34675 (`InterColorProfile`) à un TIFF classique produit
/// par l'encodeur.
///
/// Le profil est ajouté aligné en fin de fichier, puis un nouveau répertoire
/// IFD (entrées existantes triées + nouveau tag) est écrit à la suite et
/// référencé depuis l'en-tête. L'ancien IFD reste inatteignable mais inoffensif.
fn inject_tiff_icc(tiff: Vec<u8>, profile: &[u8]) -> IoResult<Vec<u8>> {
    const ICC_TAG: u16 = 34675;
    const TYPE_UNDEFINED: u16 = 7;

    if tiff.len() < 8 {
        return Err(IoError::new("encode_failed", "TIFF encodé invalide."));
    }
    let little_endian = match &tiff[0..2] {
        b"II" => true,
        b"MM" => false,
        _ => {
            return Err(IoError::new(
                "encode_failed",
                "TIFF encodé invalide (ordre des octets inconnu).",
            ));
        }
    };
    let read_u16 = |bytes: &[u8], offset: usize| -> Option<u16> {
        let raw = bytes.get(offset..offset + 2)?;
        Some(if little_endian {
            u16::from_le_bytes([raw[0], raw[1]])
        } else {
            u16::from_be_bytes([raw[0], raw[1]])
        })
    };
    let read_u32 = |bytes: &[u8], offset: usize| -> Option<u32> {
        let raw = bytes.get(offset..offset + 4)?;
        Some(if little_endian {
            u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]])
        } else {
            u32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]])
        })
    };
    let write_u16 = |bytes: &mut [u8], offset: usize, value: u16| {
        let raw = if little_endian {
            value.to_le_bytes()
        } else {
            value.to_be_bytes()
        };
        bytes[offset..offset + 2].copy_from_slice(&raw);
    };
    let write_u32 = |bytes: &mut [u8], offset: usize, value: u32| {
        let raw = if little_endian {
            value.to_le_bytes()
        } else {
            value.to_be_bytes()
        };
        bytes[offset..offset + 4].copy_from_slice(&raw);
    };

    let version =
        read_u16(&tiff, 2).ok_or_else(|| IoError::new("encode_failed", "En-tête TIFF tronqué."))?;
    if version != 42 {
        return Err(IoError::new(
            "encode_failed",
            format!("Version TIFF inattendue ({version}), BigTIFF non prise en charge."),
        ));
    }
    let ifd_offset = read_u32(&tiff, 4)
        .ok_or_else(|| IoError::new("encode_failed", "En-tête TIFF tronqué."))?
        as usize;
    if ifd_offset < 8 {
        return Err(IoError::new("encode_failed", "Offset IFD TIFF incohérent."));
    }
    let count = read_u16(&tiff, ifd_offset)
        .ok_or_else(|| IoError::new("encode_failed", "Répertoire IFD TIFF tronqué."))?
        as usize;
    let entries_start = ifd_offset
        .checked_add(2)
        .ok_or_else(|| IoError::new("encode_failed", "Répertoire IFD TIFF débordant."))?;
    let entries_end = count
        .checked_mul(12)
        .and_then(|size| entries_start.checked_add(size))
        .ok_or_else(|| IoError::new("encode_failed", "Répertoire IFD TIFF débordant."))?;
    if entries_end
        .checked_add(4)
        .is_none_or(|end| end > tiff.len())
    {
        return Err(IoError::new(
            "encode_failed",
            "Répertoire IFD TIFF tronqué.",
        ));
    }
    if count >= u16::MAX as usize {
        return Err(IoError::new(
            "encode_failed",
            "Répertoire IFD TIFF saturé d'entrées.",
        ));
    }
    let profile_len = u32::try_from(profile.len())
        .map_err(|_| IoError::new("encode_failed", "Profil ICC trop volumineux pour TIFF."))?;

    let mut entries: Vec<(u16, [u8; 12])> = Vec::with_capacity(count + 1);
    for index in 0..count {
        let start = entries_start + index * 12;
        let tag = read_u16(&tiff, start)
            .ok_or_else(|| IoError::new("encode_failed", "Entrée IFD TIFF tronquée."))?;
        if tag == ICC_TAG {
            continue;
        }
        let mut entry = [0u8; 12];
        entry.copy_from_slice(&tiff[start..start + 12]);
        entries.push((tag, entry));
    }

    let mut out = tiff;
    while out.len() % 4 != 0 {
        out.push(0);
    }
    let inline = profile.len() <= 4;
    let icc_offset = if inline {
        None
    } else {
        let offset = u32::try_from(out.len())
            .map_err(|_| IoError::new("encode_failed", "Fichier TIFF trop volumineux."))?;
        out.extend_from_slice(profile);
        while out.len() % 4 != 0 {
            out.push(0);
        }
        Some(offset)
    };
    let new_ifd_offset = u32::try_from(out.len())
        .map_err(|_| IoError::new("encode_failed", "Fichier TIFF trop volumineux."))?;

    let mut icc_entry = [0u8; 12];
    write_u16(&mut icc_entry, 0, ICC_TAG);
    write_u16(&mut icc_entry, 2, TYPE_UNDEFINED);
    write_u32(&mut icc_entry, 4, profile_len);
    if let Some(offset) = icc_offset {
        write_u32(&mut icc_entry, 8, offset);
    } else {
        icc_entry[8..8 + profile.len()].copy_from_slice(profile);
    }
    entries.push((ICC_TAG, icc_entry));
    entries.sort_by_key(|(tag, _)| *tag);

    let mut count_bytes = [0u8; 2];
    write_u16(&mut count_bytes, 0, entries.len() as u16);
    out.extend_from_slice(&count_bytes);
    for (_, entry) in &entries {
        out.extend_from_slice(entry);
    }
    let mut next_ifd = [0u8; 4];
    write_u32(&mut next_ifd, 0, 0);
    out.extend_from_slice(&next_ifd);
    write_u32(&mut out, 4, new_ifd_offset);
    Ok(out)
}

struct RawImage {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

fn decode_standard(bytes: &[u8], format: ImageFormat) -> IoResult<RawImage> {
    let image_format = match format {
        ImageFormat::Png => image::ImageFormat::Png,
        ImageFormat::Jpeg => image::ImageFormat::Jpeg,
        ImageFormat::WebP => image::ImageFormat::WebP,
        ImageFormat::Tiff => image::ImageFormat::Tiff,
        ImageFormat::Heic => {
            return Err(IoError::new(
                "unsupported_format",
                "HEIC doit être décodé par le chemin dédié.",
            ));
        }
    };
    // Refuse les dimensions démesurées avant toute allocation de pixels.
    let (width, height) = read_dimensions(bytes, format)?;
    validate_image_dimensions(width, height)?;
    let decoded = image::load_from_memory_with_format(bytes, image_format).map_err(|error| {
        IoError::new(
            "invalid_image",
            format!("Décodage {} impossible : {error}", format.extension()),
        )
    })?;
    let rgba = decoded.to_rgba8();
    let (width, height) = rgba.dimensions();
    if width == 0 || height == 0 {
        return Err(IoError::new(
            "invalid_image",
            "Image décodée de dimensions nulles.",
        ));
    }
    Ok(RawImage {
        width,
        height,
        pixels: rgba.into_raw(),
    })
}

fn decode_heic(bytes: &[u8]) -> IoResult<RawImage> {
    let meta = heif_oxide::read_metadata(bytes).map_err(|error| {
        IoError::new(
            "invalid_image",
            format!("Métadonnées HEIC illisibles : {error}"),
        )
    })?;
    validate_image_dimensions(meta.width, meta.height)?;
    let decoded = heif_oxide::decode_bytes(bytes).map_err(|error| {
        IoError::new(
            "invalid_image",
            format!("Décodage HEIC/HEIF impossible : {error}"),
        )
    })?;
    let width = decoded.width;
    let height = decoded.height;
    if width == 0 || height == 0 {
        return Err(IoError::new(
            "invalid_image",
            "Image HEIC décodée de dimensions nulles.",
        ));
    }
    let pixels = decoded.to_rgba8();
    if pixels.len() != (width as usize) * (height as usize) * 4 {
        return Err(IoError::new(
            "invalid_image",
            "Tampon HEIC décodé incohérent avec ses dimensions.",
        ));
    }
    Ok(RawImage {
        width,
        height,
        pixels,
    })
}

fn read_dimensions(bytes: &[u8], format: ImageFormat) -> IoResult<(u32, u32)> {
    let image_format = match format {
        ImageFormat::Png => image::ImageFormat::Png,
        ImageFormat::Jpeg => image::ImageFormat::Jpeg,
        ImageFormat::WebP => image::ImageFormat::WebP,
        ImageFormat::Tiff => image::ImageFormat::Tiff,
        ImageFormat::Heic => {
            return Err(IoError::new(
                "invalid_image",
                "Dimensions HEIC à lire via read_metadata.",
            ));
        }
    };
    let reader = image::ImageReader::with_format(Cursor::new(bytes), image_format);
    let (width, height) = reader.into_dimensions().map_err(|error| {
        IoError::new(
            "invalid_image",
            format!("Dimensions {} illisibles : {error}", format.extension()),
        )
    })?;
    if width == 0 || height == 0 {
        return Err(IoError::new("invalid_image", "Dimensions d'image nulles."));
    }
    Ok((width, height))
}

fn oriented_dimensions(width: u32, height: u32, orientation: u16) -> (u32, u32) {
    if (5..=8).contains(&orientation) {
        (height, width)
    } else {
        (width, height)
    }
}

fn apply_orientation(
    pixels: &[u8],
    width: u32,
    height: u32,
    orientation: u16,
) -> IoResult<(u32, u32, Vec<u8>)> {
    let w = width as usize;
    let h = height as usize;
    let expected = w
        .checked_mul(h)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| IoError::new("invalid_image", "Dimensions d'image débordantes."))?;
    if pixels.len() != expected {
        return Err(IoError::new(
            "invalid_image",
            "Tampon décodé incohérent avec ses dimensions.",
        ));
    }
    let orientation = if (1..=8).contains(&orientation) {
        orientation
    } else {
        1
    };
    if orientation == 1 {
        return Ok((width, height, pixels.to_vec()));
    }

    let (out_w, out_h) = if (5..=8).contains(&orientation) {
        (h, w)
    } else {
        (w, h)
    };
    let mut out = vec![0u8; expected];
    for y_out in 0..out_h {
        for x_out in 0..out_w {
            let (x_in, y_in) = match orientation {
                2 => (w - 1 - x_out, y_out),
                3 => (w - 1 - x_out, h - 1 - y_out),
                4 => (x_out, h - 1 - y_out),
                5 => (y_out, x_out),
                6 => (y_out, h - 1 - x_out),
                7 => (w - 1 - y_out, h - 1 - x_out),
                8 => (w - 1 - y_out, x_out),
                _ => (x_out, y_out),
            };
            let src = (y_in * w + x_in) * 4;
            let dst = (y_out * out_w + x_out) * 4;
            out[dst..dst + 4].copy_from_slice(&pixels[src..src + 4]);
        }
    }
    Ok((out_w as u32, out_h as u32, out))
}

fn read_exif(bytes: &[u8]) -> Option<exif::Exif> {
    let mut reader = exif::Reader::new();
    reader.continue_on_error(true);
    let result = reader.read_from_container(&mut Cursor::new(bytes));
    match result {
        Ok(parsed) => Some(parsed),
        Err(error) => error.distill_partial_result(|_| {}).ok(),
    }
}

fn extract_orientation(parsed: &exif::Exif) -> u16 {
    parsed
        .get_field(Tag::Orientation, In::PRIMARY)
        .and_then(|field| field.value.get_uint(0))
        .filter(|value| (1..=8).contains(value))
        .map(|value| value as u16)
        .unwrap_or(1)
}

fn rational_to_f64(field: &exif::Field) -> Option<f64> {
    match &field.value {
        Value::Rational(values) => values.first().map(|value| value.to_f64()),
        Value::SRational(values) => values.first().map(|value| value.to_f64()),
        Value::Short(values) => values.first().map(|value| *value as f64),
        Value::Long(values) => values.first().map(|value| *value as f64),
        Value::Float(values) => values.first().map(|value| *value as f64),
        Value::Double(values) => values.first().copied(),
        _ => None,
    }
    .filter(|value| value.is_finite() && *value > 0.0)
}

fn extract_resolution_dpi(parsed: &exif::Exif) -> Option<f32> {
    let x = parsed
        .get_field(Tag::XResolution, In::PRIMARY)
        .and_then(rational_to_f64);
    let y = parsed
        .get_field(Tag::YResolution, In::PRIMARY)
        .and_then(rational_to_f64);
    let value = x.or(y)?;
    let unit = parsed
        .get_field(Tag::ResolutionUnit, In::PRIMARY)
        .and_then(|field| field.value.get_uint(0))
        .unwrap_or(2);
    let dpi = if unit == 3 { value * 2.54 } else { value };
    Some(dpi as f32)
}

fn exif_tag_name(tag: Tag) -> Option<&'static str> {
    match tag {
        Tag::Make => Some("Make"),
        Tag::Model => Some("Model"),
        Tag::DateTimeOriginal => Some("DateTimeOriginal"),
        Tag::ExposureTime => Some("ExposureTime"),
        Tag::FNumber => Some("FNumber"),
        Tag::PhotographicSensitivity => Some("PhotographicSensitivity"),
        Tag::FocalLength => Some("FocalLength"),
        Tag::Software => Some("Software"),
        Tag::GPSLatitudeRef => Some("GPSLatitudeRef"),
        Tag::GPSLatitude => Some("GPSLatitude"),
        Tag::GPSLongitudeRef => Some("GPSLongitudeRef"),
        Tag::GPSLongitude => Some("GPSLongitude"),
        Tag::GPSAltitudeRef => Some("GPSAltitudeRef"),
        Tag::GPSAltitude => Some("GPSAltitude"),
        _ => None,
    }
}

fn format_exif_value(field: &exif::Field, parsed: &exif::Exif) -> Option<String> {
    match &field.value {
        Value::Ascii(parts) => {
            let joined = parts
                .iter()
                .map(|bytes| {
                    String::from_utf8_lossy(bytes)
                        .trim_matches('\0')
                        .trim()
                        .to_string()
                })
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" / ");
            if joined.is_empty() {
                None
            } else {
                Some(joined)
            }
        }
        Value::Undefined(_, _) | Value::Unknown(_, _, _) => None,
        _ => {
            let formatted = field.display_value().with_unit(parsed).to_string();
            let trimmed = formatted.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
    }
}

fn extract_exif_metadata(parsed: Option<&exif::Exif>) -> (Option<f32>, Vec<(String, String)>) {
    let Some(parsed) = parsed else {
        return (None, Vec::new());
    };
    let resolution_dpi = extract_resolution_dpi(parsed);
    let mut entries: Vec<(String, String)> = parsed
        .fields()
        .filter_map(|field| {
            let name = exif_tag_name(field.tag)?;
            let value = format_exif_value(field, parsed)?;
            Some((name.to_string(), value))
        })
        .collect();
    entries.sort();
    entries.dedup();
    (resolution_dpi, entries)
}

fn classify_profile_text(text: &str) -> Option<&'static str> {
    let lowered = text.to_ascii_lowercase();
    // Les profils étendus sont testés avant sRGB pour éviter qu'une mention
    // « sRGB » dans un texte de copyright ne masque leur description.
    if lowered.contains("display p3")
        || lowered.contains("displayp3")
        || lowered.contains("display-p3")
        || lowered.contains("dci-p3")
    {
        Some("Display P3")
    } else if lowered.contains("adobe rgb")
        || lowered.contains("adobe-rgb")
        || lowered.contains("adobergb")
    {
        Some("Adobe RGB")
    } else if lowered.contains("prophoto")
        || lowered.contains("pro photo")
        || lowered.contains("romm rgb")
    {
        Some("ProPhoto RGB")
    } else if lowered.contains("srgb") {
        Some("sRGB")
    } else {
        None
    }
}

struct IccTag {
    offset: usize,
    size: usize,
}

fn icc_tags(icc: &[u8]) -> Vec<([u8; 4], IccTag)> {
    if icc.len() < 132 {
        return Vec::new();
    }
    let count = u32::from_be_bytes([icc[128], icc[129], icc[130], icc[131]]) as usize;
    let mut tags = Vec::new();
    for index in 0..count.min(512) {
        let record = 132 + index * 12;
        if record + 12 > icc.len() {
            break;
        }
        let mut signature = [0u8; 4];
        signature.copy_from_slice(&icc[record..record + 4]);
        let offset =
            u32::from_be_bytes(icc[record + 4..record + 8].try_into().unwrap_or([0; 4])) as usize;
        let size =
            u32::from_be_bytes(icc[record + 8..record + 12].try_into().unwrap_or([0; 4])) as usize;
        if offset <= icc.len() && size <= icc.len() - offset {
            tags.push((signature, IccTag { offset, size }));
        }
    }
    tags
}

fn find_icc_tag<'a>(tags: &'a [([u8; 4], IccTag)], signature: &[u8; 4]) -> Option<&'a IccTag> {
    tags.iter()
        .find(|(sig, _)| sig == signature)
        .map(|(_, tag)| tag)
}

fn decode_utf16_be(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
        .take_while(|unit| *unit != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

fn decode_icc_description(icc: &[u8], tags: &[([u8; 4], IccTag)]) -> Option<String> {
    let tag = find_icc_tag(tags, b"desc")?;
    let data = icc.get(tag.offset..tag.offset + tag.size)?;
    if data.len() < 12 {
        return None;
    }
    match &data[0..4] {
        b"desc" => {
            let ascii_count = u32::from_be_bytes(data[8..12].try_into().ok()?) as usize;
            let end = 12usize.checked_add(ascii_count)?;
            let raw = data.get(12..end)?;
            let text = String::from_utf8_lossy(raw)
                .trim_matches('\0')
                .trim()
                .to_string();
            if text.is_empty() {
                None
            } else {
                Some(text)
            }
        }
        b"mluc" => {
            let records = u32::from_be_bytes(data[8..12].try_into().ok()?) as usize;
            let record_size = u32::from_be_bytes(data[12..16].try_into().ok()?) as usize;
            if record_size < 12 {
                return None;
            }
            let mut texts = Vec::new();
            for index in 0..records.min(16) {
                let record = 16 + index * record_size;
                if record + 12 > data.len() {
                    break;
                }
                let length =
                    u32::from_be_bytes(data[record + 4..record + 8].try_into().ok()?) as usize;
                let offset =
                    u32::from_be_bytes(data[record + 8..record + 12].try_into().ok()?) as usize;
                let end = offset.checked_add(length)?;
                if let Some(raw) = data.get(offset..end) {
                    let text = decode_utf16_be(raw);
                    if !text.trim().is_empty() {
                        texts.push(text);
                    }
                }
            }
            if texts.is_empty() {
                None
            } else {
                Some(texts.join(" / "))
            }
        }
        _ => None,
    }
}

fn decode_icc_primaries(icc: &[u8], tags: &[([u8; 4], IccTag)]) -> Option<[(f32, f32); 3]> {
    let tag = find_icc_tag(tags, b"chrm")?;
    let data = icc.get(tag.offset..tag.offset + tag.size)?;
    if data.len() < 12 + 24 || &data[0..4] != b"chrm" {
        return None;
    }
    let channels = u16::from_be_bytes([data[8], data[9]]);
    if channels != 3 {
        return None;
    }
    let fixed = |offset: usize| -> Option<f32> {
        let raw = data.get(offset..offset + 4)?;
        Some(u32::from_be_bytes(raw.try_into().ok()?) as f32 / 65536.0)
    };
    Some([
        (fixed(12)?, fixed(16)?),
        (fixed(20)?, fixed(24)?),
        (fixed(28)?, fixed(32)?),
    ])
}

fn classify_profile_primaries(primaries: [(f32, f32); 3]) -> Option<&'static str> {
    const CANDIDATES: [(&str, [(f32, f32); 3]); 4] = [
        ("sRGB", [(0.64, 0.33), (0.30, 0.60), (0.15, 0.06)]),
        ("Display P3", [(0.68, 0.32), (0.265, 0.69), (0.15, 0.06)]),
        ("Adobe RGB", [(0.64, 0.33), (0.21, 0.71), (0.15, 0.06)]),
        (
            "ProPhoto RGB",
            [(0.7347, 0.2653), (0.1596, 0.8404), (0.0366, 0.0001)],
        ),
    ];
    let mut best: Option<(&'static str, f32)> = None;
    for (label, reference) in CANDIDATES {
        let mut distance = 0.0f32;
        for ((x, y), (rx, ry)) in primaries.iter().zip(reference) {
            distance += (x - rx).powi(2) + (y - ry).powi(2);
        }
        if best.is_none_or(|(_, best_distance)| distance < best_distance) {
            best = Some((label, distance));
        }
    }
    best.filter(|(_, distance)| *distance < 0.002)
        .map(|(label, _)| label)
}

fn identify_icc_profile(icc: &[u8]) -> Option<String> {
    let tags = icc_tags(icc);
    if let Some(description) = decode_icc_description(icc, &tags) {
        if let Some(label) = classify_profile_text(&description) {
            return Some(label.to_string());
        }
    }
    if let Some(primaries) = decode_icc_primaries(icc, &tags) {
        if let Some(label) = classify_profile_primaries(primaries) {
            return Some(label.to_string());
        }
    }
    // Repli pour les profils synthétiques ou sans table de tags exploitable :
    // recherche ASCII (et UTF-16BE) des libellés connus.
    let lowered: Vec<u8> = icc.iter().map(|byte| byte.to_ascii_lowercase()).collect();
    let ascii_text = String::from_utf8_lossy(&lowered);
    if let Some(label) = classify_profile_text(&ascii_text) {
        return Some(label.to_string());
    }
    let utf16_ascii = decode_utf16_be(icc).to_ascii_lowercase();
    classify_profile_text(&utf16_ascii).map(str::to_string)
}

fn extract_icc(bytes: &[u8], format: ImageFormat) -> Option<Vec<u8>> {
    match format {
        ImageFormat::Jpeg => extract_jpeg_icc(bytes),
        ImageFormat::Png => extract_png_icc(bytes),
        ImageFormat::WebP => extract_webp_icc(bytes),
        ImageFormat::Tiff => extract_tiff_icc(bytes),
        ImageFormat::Heic => extract_heic_icc(bytes),
    }
}

fn extract_jpeg_icc(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return None;
    }
    let mut position = 2usize;
    let mut chunks: Vec<(u8, Vec<u8>)> = Vec::new();
    while position + 1 < bytes.len() {
        if bytes[position] != 0xFF {
            position += 1;
            continue;
        }
        while position < bytes.len() && bytes[position] == 0xFF {
            position += 1;
        }
        if position >= bytes.len() {
            break;
        }
        let marker = bytes[position];
        position += 1;
        if marker == 0xD9 || marker == 0xDA {
            break;
        }
        if marker == 0x01 || (0xD0..=0xD7).contains(&marker) {
            continue;
        }
        if position + 2 > bytes.len() {
            break;
        }
        let length = u16::from_be_bytes([bytes[position], bytes[position + 1]]) as usize;
        if length < 2 || position + length > bytes.len() {
            break;
        }
        let segment = &bytes[position + 2..position + length];
        position += length;
        if marker == 0xE2 && segment.len() >= 14 && segment.starts_with(b"ICC_PROFILE\0") {
            let sequence = segment[12];
            let total = segment[13];
            if total > 0 && sequence >= 1 && sequence <= total {
                chunks.push((sequence, segment[14..].to_vec()));
            }
        }
    }
    if chunks.is_empty() {
        return None;
    }
    chunks.sort_by_key(|(sequence, _)| *sequence);
    let mut profile = Vec::new();
    for (_, chunk) in chunks {
        profile.extend_from_slice(&chunk);
    }
    if profile.is_empty() {
        None
    } else {
        Some(profile)
    }
}

fn extract_png_icc(bytes: &[u8]) -> Option<Vec<u8>> {
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return None;
    }
    let mut position = 8usize;
    while position + 12 <= bytes.len() {
        let length = u32::from_be_bytes(bytes[position..position + 4].try_into().ok()?) as usize;
        let kind = &bytes[position + 4..position + 8];
        let data_start = position + 8;
        let data_end = data_start.checked_add(length)?;
        if data_end.checked_add(4)? > bytes.len() {
            break;
        }
        if kind == b"iCCP" {
            let data = &bytes[data_start..data_end];
            if let Some(nul) = data.iter().position(|&byte| byte == 0) {
                if nul + 1 < data.len() && data[nul + 1] == 0 {
                    let compressed = &data[nul + 2..];
                    let decoder = flate2::read::ZlibDecoder::new(compressed);
                    let mut output = Vec::new();
                    let limit = 64 * 1024 * 1024u64;
                    if decoder.take(limit + 1).read_to_end(&mut output).is_ok()
                        && !output.is_empty()
                        && output.len() as u64 <= limit
                    {
                        return Some(output);
                    }
                }
            }
        }
        position = data_end + 4;
    }
    None
}

fn extract_webp_icc(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WEBP" {
        return None;
    }
    let mut position = 12usize;
    while position + 8 <= bytes.len() {
        let fourcc = &bytes[position..position + 4];
        let size = u32::from_le_bytes(bytes[position + 4..position + 8].try_into().ok()?) as usize;
        let data_start = position + 8;
        let data_end = data_start.checked_add(size)?;
        if data_end > bytes.len() {
            break;
        }
        if fourcc == b"ICCP" {
            let profile = bytes[data_start..data_end].to_vec();
            return if profile.is_empty() {
                None
            } else {
                Some(profile)
            };
        }
        position = data_end + (size & 1);
    }
    None
}

fn extract_tiff_icc(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() < 8 {
        return None;
    }
    let little_endian = match &bytes[0..2] {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let read_u16 = |offset: usize| -> Option<u16> {
        let raw = bytes.get(offset..offset + 2)?;
        Some(if little_endian {
            u16::from_le_bytes([raw[0], raw[1]])
        } else {
            u16::from_be_bytes([raw[0], raw[1]])
        })
    };
    let read_u32 = |offset: usize| -> Option<u32> {
        let raw = bytes.get(offset..offset + 4)?;
        Some(if little_endian {
            u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]])
        } else {
            u32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]])
        })
    };
    if read_u16(2)? != 42 {
        return None;
    }
    let ifd_offset = read_u32(4)? as usize;
    let count = read_u16(ifd_offset)? as usize;
    for index in 0..count {
        let entry = ifd_offset.checked_add(2)?.checked_add(index * 12)?;
        if entry + 12 > bytes.len() {
            break;
        }
        let tag = read_u16(entry)?;
        if tag != 34675 {
            continue;
        }
        let field_type = read_u16(entry + 2)?;
        let value_count = read_u32(entry + 4)? as usize;
        let unit_size = match field_type {
            3 | 8 => 2usize,
            4 | 9 | 11 => 4usize,
            5 | 10 | 12 => 8usize,
            _ => 1usize,
        };
        let total = value_count.checked_mul(unit_size)?;
        if total == 0 || total > 64 * 1024 * 1024 {
            return None;
        }
        if total <= 4 {
            return Some(bytes.get(entry + 8..entry + 8 + total)?.to_vec());
        }
        let offset = read_u32(entry + 8)? as usize;
        let end = offset.checked_add(total)?;
        return Some(bytes.get(offset..end)?.to_vec());
    }
    None
}

fn extract_heic_icc(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() < 12 {
        return None;
    }
    for position in 4..bytes.len().saturating_sub(8) {
        if &bytes[position..position + 4] != b"colr" {
            continue;
        }
        let profile_type = &bytes[position + 4..position + 8];
        if profile_type != b"prof" && profile_type != b"rICC" {
            continue;
        }
        let box_start = position - 4;
        let size = u32::from_be_bytes(bytes[box_start..box_start + 4].try_into().ok()?) as usize;
        let data_start = position + 8;
        if size == 0 {
            let profile = bytes[data_start..].to_vec();
            return if profile.is_empty() {
                None
            } else {
                Some(profile)
            };
        }
        if size < 12 || size == 1 {
            continue;
        }
        let box_end = box_start.checked_add(size)?;
        if box_end > bytes.len() || box_end <= data_start {
            continue;
        }
        let profile = bytes[data_start..box_end].to_vec();
        return if profile.is_empty() {
            None
        } else {
            Some(profile)
        };
    }
    None
}

fn composite_on_white_rgba(pixels: &[u8]) -> Vec<u8> {
    let mut output = pixels.to_vec();
    for pixel in output.chunks_exact_mut(4) {
        let alpha = pixel[3] as u32;
        if alpha < 255 {
            let inverse = 255 - alpha;
            for channel in &mut pixel[..3] {
                *channel = ((*channel as u32 * alpha + 255 * inverse + 127) / 255) as u8;
            }
            pixel[3] = 255;
        }
    }
    output
}

fn composite_on_white_rgb(pixels: &[u8]) -> Vec<u8> {
    let mut output = Vec::with_capacity(pixels.len() / 4 * 3);
    for pixel in pixels.chunks_exact(4) {
        let alpha = pixel[3] as u32;
        let inverse = 255 - alpha;
        for channel in &pixel[..3] {
            output.push(((*channel as u32 * alpha + 255 * inverse + 127) / 255) as u8);
        }
    }
    output
}

fn normalized_jpeg_quality(quality: f32) -> u8 {
    let clamped = if quality.is_nan() {
        0.9
    } else {
        quality.clamp(0.1, 1.0)
    };
    (clamped * 100.0).round().clamp(1.0, 100.0) as u8
}
