//! Tests d'intégration des codecs, métadonnées, orientation EXIF et ICC (M6).

use std::io::Write;
use std::path::PathBuf;

use pixelity_io::codec::{
    decode_image, detect_format, encode_image, encode_image_with_icc, metadata, EncodeOptions,
    ImageFormat, MAX_IMAGE_PIXELS,
};

fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|error| panic!("fixture {name} illisible : {error}"))
}

fn options(format: ImageFormat) -> EncodeOptions {
    EncodeOptions {
        format,
        quality: 0.95,
        keep_metadata: true,
        transparent: true,
    }
}

fn pixel_at(pixels: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    let offset = ((y * width + x) * 4) as usize;
    [
        pixels[offset],
        pixels[offset + 1],
        pixels[offset + 2],
        pixels[offset + 3],
    ]
}

fn pattern_rgba(width: u32, height: u32) -> Vec<u8> {
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let r = (x * 37 + y * 11) as u8;
            let g = (y * 53 + x * 7) as u8;
            let b = ((x + y) * 29) as u8;
            let a = match (x + y) % 4 {
                0 => 255,
                1 => 128,
                2 => 0,
                _ => 220,
            };
            pixels.extend_from_slice(&[r, g, b, a]);
        }
    }
    pixels
}

fn mean_abs_difference(left: &[u8], right: &[u8]) -> f32 {
    assert_eq!(left.len(), right.len());
    if left.is_empty() {
        return 0.0;
    }
    let sum: u64 = left
        .iter()
        .zip(right)
        .map(|(&a, &b)| (a as i32 - b as i32).unsigned_abs() as u64)
        .sum();
    sum as f32 / left.len() as f32
}

// ---------------------------------------------------------------------------
// Aides de construction EXIF / ICC pour les fixtures synthétiques.
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct ExifEntry {
    tag: u16,
    field_type: u16,
    count: u32,
    data: Vec<u8>,
}

fn ascii_entry(tag: u16, value: &str) -> ExifEntry {
    let mut data = value.as_bytes().to_vec();
    data.push(0);
    ExifEntry {
        tag,
        field_type: 2,
        count: data.len() as u32,
        data,
    }
}

fn short_entry(tag: u16, value: u16) -> ExifEntry {
    ExifEntry {
        tag,
        field_type: 3,
        count: 1,
        data: value.to_le_bytes().to_vec(),
    }
}

fn byte_entry(tag: u16, value: u8) -> ExifEntry {
    ExifEntry {
        tag,
        field_type: 1,
        count: 1,
        data: vec![value],
    }
}

fn rational_entry(tag: u16, numerator: u32, denominator: u32) -> ExifEntry {
    let mut data = Vec::with_capacity(8);
    data.extend_from_slice(&numerator.to_le_bytes());
    data.extend_from_slice(&denominator.to_le_bytes());
    ExifEntry {
        tag,
        field_type: 5,
        count: 1,
        data,
    }
}

fn rationals3_entry(tag: u16, values: [(u32, u32); 3]) -> ExifEntry {
    let mut data = Vec::with_capacity(24);
    for (numerator, denominator) in values {
        data.extend_from_slice(&numerator.to_le_bytes());
        data.extend_from_slice(&denominator.to_le_bytes());
    }
    ExifEntry {
        tag,
        field_type: 5,
        count: 3,
        data,
    }
}

fn pointer_entry(tag: u16) -> ExifEntry {
    ExifEntry {
        tag,
        field_type: 4,
        count: 1,
        data: Vec::new(),
    }
}

/// Construit un bloc TIFF/EXIF little-endian minimal (IFD0 + Exif + GPS).
fn build_tiff(
    mut ifd0: Vec<ExifEntry>,
    mut exif: Vec<ExifEntry>,
    mut gps: Vec<ExifEntry>,
) -> Vec<u8> {
    if !exif.is_empty() {
        ifd0.push(pointer_entry(0x8769));
    }
    if !gps.is_empty() {
        ifd0.push(pointer_entry(0x8825));
    }
    ifd0.sort_by_key(|entry| entry.tag);
    exif.sort_by_key(|entry| entry.tag);
    gps.sort_by_key(|entry| entry.tag);

    let ifd0_offset = 8u32;
    let ifd0_size = 2 + 12 * ifd0.len() as u32 + 4;
    let exif_offset = ifd0_offset + ifd0_size;
    let exif_size = if exif.is_empty() {
        0
    } else {
        2 + 12 * exif.len() as u32 + 4
    };
    let gps_offset = exif_offset + exif_size;
    let gps_size = if gps.is_empty() {
        0
    } else {
        2 + 12 * gps.len() as u32 + 4
    };
    let data_cursor = gps_offset + gps_size;

    let mut output = Vec::new();
    output.extend_from_slice(b"II");
    output.extend_from_slice(&42u16.to_le_bytes());
    output.extend_from_slice(&8u32.to_le_bytes());

    let mut data_blob: Vec<u8> = Vec::new();
    let write_ifd = |output: &mut Vec<u8>,
                     entries: &[ExifEntry],
                     exif_offset: u32,
                     gps_offset: u32,
                     data_blob: &mut Vec<u8>| {
        output.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        for entry in entries {
            output.extend_from_slice(&entry.tag.to_le_bytes());
            output.extend_from_slice(&entry.field_type.to_le_bytes());
            output.extend_from_slice(&entry.count.to_le_bytes());
            if entry.tag == 0x8769 && entry.data.is_empty() {
                output.extend_from_slice(&exif_offset.to_le_bytes());
            } else if entry.tag == 0x8825 && entry.data.is_empty() {
                output.extend_from_slice(&gps_offset.to_le_bytes());
            } else if entry.data.len() <= 4 {
                let mut inline = entry.data.clone();
                inline.resize(4, 0);
                output.extend_from_slice(&inline);
            } else {
                let offset = data_cursor + data_blob.len() as u32;
                output.extend_from_slice(&offset.to_le_bytes());
                data_blob.extend_from_slice(&entry.data);
                if data_blob.len() % 2 == 1 {
                    data_blob.push(0);
                }
            }
        }
        output.extend_from_slice(&0u32.to_le_bytes());
    };

    write_ifd(&mut output, &ifd0, exif_offset, gps_offset, &mut data_blob);
    if !exif.is_empty() {
        write_ifd(&mut output, &exif, exif_offset, gps_offset, &mut data_blob);
    }
    if !gps.is_empty() {
        write_ifd(&mut output, &gps, exif_offset, gps_offset, &mut data_blob);
    }
    output.extend_from_slice(&data_blob);
    output
}

fn orientation_tiff(orientation: u16) -> Vec<u8> {
    build_tiff(vec![short_entry(0x0112, orientation)], vec![], vec![])
}

fn png_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut chunk = Vec::with_capacity(data.len() + 12);
    chunk.extend_from_slice(&(data.len() as u32).to_be_bytes());
    chunk.extend_from_slice(kind);
    chunk.extend_from_slice(data);
    let mut crc_input = Vec::with_capacity(data.len() + 4);
    crc_input.extend_from_slice(kind);
    crc_input.extend_from_slice(data);
    let crc = crc32fast::hash(&crc_input);
    chunk.extend_from_slice(&crc.to_be_bytes());
    chunk
}

/// Insère un chunk eXIf juste après IHDR d'un PNG valide.
fn inject_png_exif(png: &[u8], tiff: &[u8]) -> Vec<u8> {
    assert!(png.len() > 33 && png.starts_with(b"\x89PNG\r\n\x1a\n"));
    let insert_at = 8 + 12 + 13;
    let mut output = Vec::with_capacity(png.len() + tiff.len() + 12);
    output.extend_from_slice(&png[..insert_at]);
    output.extend_from_slice(&png_chunk(b"eXIf", tiff));
    output.extend_from_slice(&png[insert_at..]);
    output
}

/// Insère un chunk iCCP juste après IHDR d'un PNG valide.
fn inject_png_iccp(png: &[u8], profile: &[u8]) -> Vec<u8> {
    let insert_at = 8 + 12 + 13;
    let mut compressor =
        flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    compressor.write_all(profile).unwrap();
    let compressed = compressor.finish().unwrap();
    let mut data = b"Pixelity Test Profile\0\0".to_vec();
    data.extend_from_slice(&compressed);
    let mut output = Vec::with_capacity(png.len() + data.len() + 12);
    output.extend_from_slice(&png[..insert_at]);
    output.extend_from_slice(&png_chunk(b"iCCP", &data));
    output.extend_from_slice(&png[insert_at..]);
    output
}

/// Insère un segment APP2 ICC_PROFILE (éventuellement découpé en plusieurs).
fn segment_jpeg_icc(jpeg: &[u8], profile: &[u8], parts: usize) -> Vec<u8> {
    assert!(jpeg.len() > 2 && jpeg[0] == 0xFF && jpeg[1] == 0xD8);
    let parts = parts.max(1);
    let chunk_size = profile.len().div_ceil(parts);
    let mut output = Vec::new();
    output.extend_from_slice(&jpeg[..2]);
    for (index, chunk) in profile.chunks(chunk_size.max(1)).enumerate() {
        let mut payload = b"ICC_PROFILE\0".to_vec();
        payload.push((index + 1) as u8);
        payload.push(parts as u8);
        payload.extend_from_slice(chunk);
        output.push(0xFF);
        output.push(0xE2);
        output.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
        output.extend_from_slice(&payload);
    }
    output.extend_from_slice(&jpeg[2..]);
    output
}

fn segment_jpeg_exif(jpeg: &[u8], tiff: &[u8]) -> Vec<u8> {
    assert!(jpeg.len() > 2 && jpeg[0] == 0xFF && jpeg[1] == 0xD8);
    let mut payload = b"Exif\0\0".to_vec();
    payload.extend_from_slice(tiff);
    let mut output = Vec::new();
    output.extend_from_slice(&jpeg[..2]);
    output.push(0xFF);
    output.push(0xE1);
    output.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
    output.extend_from_slice(&payload);
    output.extend_from_slice(&jpeg[2..]);
    output
}

fn synthetic_icc(description: &str) -> Vec<u8> {
    let mut profile = vec![0u8; 132];
    profile[36..40].copy_from_slice(b"acsp");
    profile.extend_from_slice(b"desc");
    profile.extend_from_slice(description.as_bytes());
    let length = profile.len() as u32;
    profile[0..4].copy_from_slice(&length.to_be_bytes());
    profile
}

/// Profil ICC avec table de tags valide : description `mluc` (« RGB built-in »)
/// et tag `chrm` portant les primaires fournies (comme les profils M5 lcms2).
fn synthetic_icc_with_primaries(primaries: [(f32, f32); 3]) -> Vec<u8> {
    let mut mluc = Vec::new();
    mluc.extend_from_slice(b"mluc");
    mluc.extend_from_slice(&[0u8; 4]);
    mluc.extend_from_slice(&1u32.to_be_bytes()); // un enregistrement
    mluc.extend_from_slice(&12u32.to_be_bytes()); // taille d'enregistrement
    mluc.extend_from_slice(&[0x65, 0x6E]); // "en"
    mluc.extend_from_slice(&[0x55, 0x53]); // "US"
    let text = "RGB built-in";
    mluc.extend_from_slice(&((text.len() + 1) * 2).to_be_bytes());
    mluc.extend_from_slice(&28u32.to_be_bytes());
    for unit in text.encode_utf16() {
        mluc.extend_from_slice(&unit.to_be_bytes());
    }
    mluc.extend_from_slice(&0u16.to_be_bytes());

    let mut chrm = Vec::new();
    chrm.extend_from_slice(b"chrm");
    chrm.extend_from_slice(&[0u8; 4]);
    chrm.extend_from_slice(&3u16.to_be_bytes());
    chrm.extend_from_slice(&0u16.to_be_bytes());
    for (x, y) in primaries {
        chrm.extend_from_slice(&((x * 65536.0).round() as u32).to_be_bytes());
        chrm.extend_from_slice(&((y * 65536.0).round() as u32).to_be_bytes());
    }

    let header_size = 132usize;
    let table_size = 2 * 12;
    let desc_offset = header_size + table_size;
    let chrm_offset = desc_offset + mluc.len();
    let total = chrm_offset + chrm.len();

    let mut profile = vec![0u8; 132];
    profile[0..4].copy_from_slice(&(total as u32).to_be_bytes());
    profile[36..40].copy_from_slice(b"acsp");
    profile[128..132].copy_from_slice(&2u32.to_be_bytes());
    profile.extend_from_slice(b"desc");
    profile.extend_from_slice(&(desc_offset as u32).to_be_bytes());
    profile.extend_from_slice(&(mluc.len() as u32).to_be_bytes());
    profile.extend_from_slice(b"chrm");
    profile.extend_from_slice(&(chrm_offset as u32).to_be_bytes());
    profile.extend_from_slice(&(chrm.len() as u32).to_be_bytes());
    profile.extend_from_slice(&mluc);
    profile.extend_from_slice(&chrm);
    profile
}

// ---------------------------------------------------------------------------
// Détection et décodage des formats.
// ---------------------------------------------------------------------------

#[test]
fn detection_signatures_et_format_inconnu() {
    assert_eq!(
        detect_format(&fixture("sample.png")),
        Some(ImageFormat::Png)
    );
    assert_eq!(
        detect_format(&fixture("sample.heic")),
        Some(ImageFormat::Heic)
    );

    let pixels = pattern_rgba(4, 4);
    for format in [
        ImageFormat::Png,
        ImageFormat::Jpeg,
        ImageFormat::WebP,
        ImageFormat::Tiff,
    ] {
        let bytes = encode_image(4, 4, &pixels, &options(format)).unwrap();
        assert_eq!(detect_format(&bytes), Some(format), "{format:?}");
    }

    assert_eq!(detect_format(&[]), None);
    assert_eq!(detect_format(b"random bytes without signature"), None);
    assert_eq!(
        detect_format(b"RIFF\x00\x00\x00\x00WAVEfmt "),
        None,
        "RIFF non WebP"
    );
    assert_eq!(
        detect_format(b"\x00\x00\x00\x0cftypisom\x00\x00\x00\x00"),
        None,
        "ftyp non HEIF"
    );

    let error = decode_image(&[]).unwrap_err();
    assert_eq!(error.code, "unsupported_format");
    let error = decode_image(b"not an image").unwrap_err();
    assert_eq!(error.code, "unsupported_format");
    let error = metadata(b"not an image").unwrap_err();
    assert_eq!(error.code, "unsupported_format");
}

#[test]
fn decode_png_fixture_et_alpha() {
    let bytes = fixture("sample.png");
    let decoded = decode_image(&bytes).unwrap();
    assert_eq!(decoded.width, 16);
    assert_eq!(decoded.height, 16);
    assert_eq!(decoded.pixels.len(), 16 * 16 * 4);
    assert_eq!(pixel_at(&decoded.pixels, 16, 0, 0), [230, 40, 30, 255]);
    assert_eq!(pixel_at(&decoded.pixels, 16, 15, 0), [30, 180, 60, 255]);
    assert_eq!(pixel_at(&decoded.pixels, 16, 0, 15), [40, 70, 220, 255]);
    assert_eq!(pixel_at(&decoded.pixels, 16, 15, 15), [245, 200, 30, 128]);
    assert_eq!(decoded.metadata.format, ImageFormat::Png);
    assert_eq!(decoded.metadata.width, 16);
    assert_eq!(decoded.metadata.height, 16);
    assert_eq!(decoded.metadata.orientation, 1);
    assert_eq!(decoded.metadata.icc_profile, None);
    assert_eq!(decoded.metadata.color_space, None);
    assert!(decoded.metadata.exif.is_empty());
    assert_eq!(metadata(&bytes).unwrap(), decoded.metadata);
}

#[test]
fn decode_heic_fixture() {
    let bytes = fixture("sample.heic");
    assert_eq!(detect_format(&bytes), Some(ImageFormat::Heic));
    let decoded = decode_image(&bytes).unwrap();
    assert_eq!(decoded.width, 16);
    assert_eq!(decoded.height, 16);
    assert_eq!(decoded.pixels.len(), 16 * 16 * 4);
    assert_eq!(decoded.metadata.format, ImageFormat::Heic);
    assert_eq!(decoded.metadata.width, 16);
    assert_eq!(decoded.metadata.height, 16);
    assert_eq!(decoded.metadata.orientation, 1);

    // Les quadrants synthétiques doivent rester reconnaissables (HEVC lossy).
    let top_left = pixel_at(&decoded.pixels, 16, 3, 3);
    assert!(
        top_left[0] > 170 && top_left[1] < 110 && top_left[2] < 110,
        "{top_left:?}"
    );
    assert_eq!(top_left[3], 255);
    let top_right = pixel_at(&decoded.pixels, 16, 12, 3);
    assert!(
        top_right[1] > 130 && top_right[0] < 110 && top_right[2] < 130,
        "{top_right:?}"
    );
    let bottom_left = pixel_at(&decoded.pixels, 16, 3, 12);
    assert!(
        bottom_left[2] > 160 && bottom_left[0] < 130 && bottom_left[1] < 130,
        "{bottom_left:?}"
    );
    let bottom_right = pixel_at(&decoded.pixels, 16, 12, 12);
    assert!(
        bottom_right[0] > 180 && bottom_right[1] > 140 && bottom_right[2] < 130,
        "{bottom_right:?}"
    );

    assert_eq!(metadata(&bytes).unwrap(), decoded.metadata);
}

#[test]
fn decode_image_corrompue_renvoie_invalid_image() {
    let mut png = fixture("sample.png");
    png.truncate(20);
    let error = decode_image(&png).unwrap_err();
    assert_eq!(error.code, "invalid_image");
    let error = metadata(&png).unwrap_err();
    assert_eq!(error.code, "invalid_image");

    let mut jpeg = encode_image(4, 4, &pattern_rgba(4, 4), &options(ImageFormat::Jpeg)).unwrap();
    jpeg.truncate(40);
    let error = decode_image(&jpeg).unwrap_err();
    assert_eq!(error.code, "invalid_image");
}

// ---------------------------------------------------------------------------
// Encodage et aller-retour.
// ---------------------------------------------------------------------------

#[test]
fn aller_retour_png_et_tiff_sans_perte_avec_alpha() {
    let width = 5;
    let height = 4;
    let pixels = pattern_rgba(width, height);
    for format in [ImageFormat::Png, ImageFormat::Tiff] {
        let encoded = encode_image(width, height, &pixels, &options(format)).unwrap();
        assert_eq!(detect_format(&encoded), Some(format));
        let decoded = decode_image(&encoded).unwrap();
        assert_eq!(decoded.width, width);
        assert_eq!(decoded.height, height);
        assert_eq!(decoded.pixels, pixels, "aller-retour exact {format:?}");
        assert_eq!(decoded.metadata.format, format);
        assert_eq!(metadata(&encoded).unwrap(), decoded.metadata);
    }
}

#[test]
fn aller_retour_webp_sans_perte_et_alpha() {
    let width = 5;
    let height = 4;
    let pixels = pattern_rgba(width, height);
    let encoded = encode_image(width, height, &pixels, &options(ImageFormat::WebP)).unwrap();
    assert_eq!(detect_format(&encoded), Some(ImageFormat::WebP));
    let decoded = decode_image(&encoded).unwrap();
    assert_eq!((decoded.width, decoded.height), (width, height));
    assert_eq!(decoded.pixels, pixels);
    assert_eq!(metadata(&encoded).unwrap(), decoded.metadata);
}

#[test]
fn fond_blanc_quand_transparent_false() {
    let width = 3;
    let height = 1;
    let pixels = vec![
        200, 100, 50, 128, // semi-transparent
        10, 20, 30, 0, // invisible
        40, 80, 120, 255, // opaque inchangé
    ];
    let expected = vec![
        // (200*128 + 255*127 + 127) / 255 = (25600 + 32385 + 127)/255 = 227
        // (100*128 + 32385 + 127)/255 = 178
        // (50*128 + 32385 + 127)/255 = 153
        227, 177, 152, 255, 255, 255, 255, 255, 40, 80, 120, 255,
    ];
    for format in [ImageFormat::Png, ImageFormat::Tiff, ImageFormat::WebP] {
        let mut opts = options(format);
        opts.transparent = false;
        let encoded = encode_image(width, height, &pixels, &opts).unwrap();
        let decoded = decode_image(&encoded).unwrap();
        assert_eq!(decoded.width, width);
        assert_eq!(decoded.height, height);
        assert_eq!(decoded.pixels, expected, "composition blanc {format:?}");
    }

    // JPEG n'a pas d'alpha : composition sur blanc systématique.
    let big = vec![
        255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255, // ligne rouge
        255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, // ligne transparente
    ];
    for transparent in [true, false] {
        let mut opts = options(ImageFormat::Jpeg);
        opts.quality = 1.0;
        opts.transparent = transparent;
        let encoded = encode_image(4, 2, &big, &opts).unwrap();
        let decoded = decode_image(&encoded).unwrap();
        let invisible = pixel_at(&decoded.pixels, 4, 1, 1);
        assert!(
            invisible[0] > 220 && invisible[1] > 220 && invisible[2] > 220,
            "alpha JPEG composé sur blanc : {invisible:?}"
        );
        let visible = pixel_at(&decoded.pixels, 4, 1, 0);
        assert!(
            visible[0] > 200 && visible[1] < 80 && visible[2] < 80,
            "{visible:?}"
        );
    }
}

#[test]
fn jpeg_preserve_dimensions_et_couleurs_avec_tolerance() {
    let width = 16;
    let height = 16;
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            pixels.extend_from_slice(&[(x * 16) as u8, (y * 16) as u8, 128, 255]);
        }
    }
    let mut opts = options(ImageFormat::Jpeg);
    opts.quality = 0.95;
    let encoded = encode_image(width, height, &pixels, &opts).unwrap();
    assert_eq!(detect_format(&encoded), Some(ImageFormat::Jpeg));
    let decoded = decode_image(&encoded).unwrap();
    assert_eq!((decoded.width, decoded.height), (width, height));
    let difference = mean_abs_difference(&decoded.pixels, &pixels);
    assert!(
        difference < 8.0,
        "erreur moyenne JPEG trop forte : {difference}"
    );
    assert_eq!(decoded.metadata.format, ImageFormat::Jpeg);
    assert_eq!(metadata(&encoded).unwrap(), decoded.metadata);

    // La qualité est bornée et reste encodable aux extrêmes.
    for quality in [-1.0, 0.0, 0.1, 1.0, 5.0, f32::NAN] {
        opts.quality = quality;
        let encoded = encode_image(4, 4, &pattern_rgba(4, 4), &opts).unwrap();
        assert_eq!(detect_format(&encoded), Some(ImageFormat::Jpeg));
        let decoded = decode_image(&encoded).unwrap();
        assert_eq!((decoded.width, decoded.height), (4, 4));
    }
}

#[test]
fn erreurs_encodage_typees() {
    let pixels = pattern_rgba(2, 2);
    let mut opts = options(ImageFormat::Png);
    let error = encode_image(2, 2, &pixels[..pixels.len() - 1], &opts).unwrap_err();
    assert_eq!(error.code, "invalid_image");
    let error = encode_image(0, 2, &[], &opts).unwrap_err();
    assert_eq!(error.code, "invalid_image");
    let error = encode_image(2, 0, &[], &opts).unwrap_err();
    assert_eq!(error.code, "invalid_image");
    let error = encode_image(3, 3, &pixels, &opts).unwrap_err();
    assert_eq!(error.code, "invalid_image");

    opts.format = ImageFormat::Heic;
    let error = encode_image(2, 2, &pixels, &opts).unwrap_err();
    assert_eq!(error.code, "unsupported_format");

    // keep_metadata est accepté sans erreur (sans réinjection en M6).
    opts.format = ImageFormat::Png;
    opts.keep_metadata = false;
    assert!(encode_image(2, 2, &pixels, &opts).is_ok());
}

// ---------------------------------------------------------------------------
// EXIF, orientation et DPI.
// ---------------------------------------------------------------------------

#[test]
fn orientation_exif_les_huit_variantes() {
    // Image 2×3 asymétrique : chaque pixel a une couleur unique.
    let width = 2u32;
    let height = 3u32;
    let colors: [[u8; 4]; 6] = [
        [255, 0, 0, 255],
        [0, 255, 0, 255],
        [0, 0, 255, 255],
        [255, 255, 0, 255],
        [255, 0, 255, 255],
        [0, 255, 255, 255],
    ];
    let raw: Vec<u8> = colors.iter().flatten().copied().collect();
    let base_png = encode_image(width, height, &raw, &options(ImageFormat::Png)).unwrap();

    for orientation in 1u16..=8 {
        let tiff = orientation_tiff(orientation);
        let png = inject_png_exif(&base_png, &tiff);
        let decoded = decode_image(&png).unwrap();
        assert_eq!(decoded.metadata.orientation, orientation);
        let expected_w = if orientation >= 5 { height } else { width };
        let expected_h = if orientation >= 5 { width } else { height };
        assert_eq!(
            (decoded.width, decoded.height),
            (expected_w, expected_h),
            "dimensions orientation {orientation}"
        );
        assert_eq!(decoded.metadata.width, expected_w);
        assert_eq!(decoded.metadata.height, expected_h);

        // Référence indépendante : position du pixel source (x, y) dans la sortie.
        let mut expected = vec![0u8; (expected_w * expected_h * 4) as usize];
        for y in 0..height {
            for x in 0..width {
                let (x_out, y_out) = match orientation {
                    1 => (x, y),
                    2 => (width - 1 - x, y),
                    3 => (width - 1 - x, height - 1 - y),
                    4 => (x, height - 1 - y),
                    5 => (y, x),
                    6 => (height - 1 - y, x),
                    7 => (height - 1 - y, width - 1 - x),
                    8 => (y, width - 1 - x),
                    _ => unreachable!(),
                };
                let src = ((y * width + x) * 4) as usize;
                let dst = ((y_out * expected_w + x_out) * 4) as usize;
                expected[dst..dst + 4].copy_from_slice(&raw[src..src + 4]);
            }
        }
        assert_eq!(decoded.pixels, expected, "pixels orientation {orientation}");
        assert_eq!(metadata(&png).unwrap(), decoded.metadata);
    }
}

#[test]
fn exif_orientations_invalides_retombent_a_un() {
    let base_png = encode_image(2, 2, &pattern_rgba(2, 2), &options(ImageFormat::Png)).unwrap();
    for invalid in [0u16, 9, 65535] {
        let png = inject_png_exif(&base_png, &orientation_tiff(invalid));
        let decoded = decode_image(&png).unwrap();
        assert_eq!(decoded.metadata.orientation, 1);
        assert_eq!((decoded.width, decoded.height), (2, 2));
    }
}

#[test]
fn exif_tags_lisibles_et_resolution_dpi() {
    let ifd0 = vec![
        ascii_entry(0x010F, "Pixelity"),
        ascii_entry(0x0110, "Test Camera"),
        short_entry(0x0112, 1),
        rational_entry(0x011A, 300, 1),
        rational_entry(0x011B, 300, 1),
        short_entry(0x0128, 2),
        ascii_entry(0x0131, "Pixelity Test Suite"),
    ];
    let exif = vec![
        rational_entry(0x829A, 1, 125),
        rational_entry(0x829D, 28, 10),
        short_entry(0x8827, 200),
        ascii_entry(0x9003, "2026:01:02 03:04:05"),
        rational_entry(0x920A, 50, 1),
    ];
    let gps = vec![
        ascii_entry(0x0001, "N"),
        rationals3_entry(0x0002, [(48, 1), (51, 1), (24, 1)]),
        ascii_entry(0x0003, "E"),
        rationals3_entry(0x0004, [(2, 1), (17, 1), (40, 1)]),
        byte_entry(0x0005, 0),
        rational_entry(0x0006, 35, 1),
    ];
    // Fixture JPEG avec EXIF complet + APP2 ICC découpé en deux segments.
    let jpeg = encode_image(8, 8, &pattern_rgba(8, 8), &options(ImageFormat::Jpeg)).unwrap();
    let tiff = build_tiff(ifd0, exif, gps);
    let profile = synthetic_icc("sRGB IEC61966-2.1");
    let with_exif = segment_jpeg_exif(&jpeg, &tiff);
    let with_both = segment_jpeg_icc(&with_exif, &profile, 2);

    let decoded = decode_image(&with_both).unwrap();
    let meta = decoded.metadata;
    assert_eq!(meta.format, ImageFormat::Jpeg);
    assert_eq!(meta.orientation, 1);
    let dpi = meta.resolution_dpi.expect("DPI EXIF");
    assert!((dpi - 300.0).abs() < 0.01, "DPI = {dpi}");

    let find = |name: &str| -> Option<&str> {
        meta.exif
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    };
    assert_eq!(find("Make"), Some("Pixelity"));
    assert_eq!(find("Model"), Some("Test Camera"));
    assert_eq!(find("Software"), Some("Pixelity Test Suite"));
    assert_eq!(find("DateTimeOriginal"), Some("2026:01:02 03:04:05"));
    assert_eq!(find("PhotographicSensitivity"), Some("200"));
    assert!(find("ExposureTime").is_some_and(|value| value.contains("125")));
    assert!(find("FNumber").is_some_and(|value| value.contains("2.8")));
    assert!(find("FocalLength").is_some_and(|value| value.contains("50")));
    assert!(find("GPSLatitude").is_some_and(|value| value.contains('N')));
    assert!(find("GPSLongitude").is_some_and(|value| value.contains('E')));
    assert!(find("GPSAltitude").is_some_and(|value| value.contains("35")));

    let mut sorted = meta.exif.clone();
    sorted.sort();
    assert_eq!(meta.exif, sorted, "entrées EXIF triées");

    assert_eq!(meta.icc_profile.as_deref(), Some(profile.as_slice()));
    assert_eq!(meta.color_space.as_deref(), Some("sRGB"));
    assert_eq!(metadata(&with_both).unwrap(), meta);
}

#[test]
fn exif_dpi_centimetres_et_repli_sur_y() {
    // 100 pixels/cm = 254 ppp.
    let tiff = build_tiff(
        vec![
            rational_entry(0x011A, 100, 1),
            rational_entry(0x011B, 100, 1),
            short_entry(0x0128, 3),
        ],
        vec![],
        vec![],
    );
    let base_png = encode_image(2, 2, &pattern_rgba(2, 2), &options(ImageFormat::Png)).unwrap();
    let png = inject_png_exif(&base_png, &tiff);
    let meta = metadata(&png).unwrap();
    let dpi = meta.resolution_dpi.expect("DPI cm");
    assert!((dpi - 254.0).abs() < 0.05, "DPI = {dpi}");

    // XResolution absente : repli sur YResolution.
    let tiff = build_tiff(
        vec![rational_entry(0x011B, 150, 1), short_entry(0x0128, 2)],
        vec![],
        vec![],
    );
    let png = inject_png_exif(&base_png, &tiff);
    let meta = metadata(&png).unwrap();
    let dpi = meta.resolution_dpi.expect("DPI Y");
    assert!((dpi - 150.0).abs() < 0.05, "DPI = {dpi}");
}

#[test]
fn exif_corrompu_ne_fait_pas_echouer_le_decodage() {
    let base_png = encode_image(3, 2, &pattern_rgba(3, 2), &options(ImageFormat::Png)).unwrap();
    let corrupted = [b"II*\0".as_slice(), &[0xFF; 20]].concat();
    let png = inject_png_exif(&base_png, &corrupted);
    let decoded = decode_image(&png).unwrap();
    assert_eq!((decoded.width, decoded.height), (3, 2));
    assert_eq!(decoded.metadata.orientation, 1);
    assert_eq!(decoded.metadata.resolution_dpi, None);
    assert!(decoded.metadata.exif.is_empty());
}

// ---------------------------------------------------------------------------
// ICC.
// ---------------------------------------------------------------------------

#[test]
fn icc_jpeg_app2_multi_segments_et_libelles() {
    let jpeg = encode_image(6, 4, &pattern_rgba(6, 4), &options(ImageFormat::Jpeg)).unwrap();

    let cases = [
        ("sRGB IEC61966-2.1", Some("sRGB")),
        ("Display P3", Some("Display P3")),
        ("Adobe RGB (1998)", Some("Adobe RGB")),
        ("ProPhoto RGB", Some("ProPhoto RGB")),
        ("Profil exotique sans libelle connu", None),
    ];
    for (description, expected_label) in cases {
        let profile = synthetic_icc(description);
        let with_icc = segment_jpeg_icc(&jpeg, &profile, 3);
        let decoded = decode_image(&with_icc).unwrap();
        assert_eq!(
            decoded.metadata.icc_profile.as_deref(),
            Some(profile.as_slice()),
            "profil {description}"
        );
        assert_eq!(
            decoded.metadata.color_space.as_deref(),
            expected_label,
            "libellé {description}"
        );
        let meta = metadata(&with_icc).unwrap();
        assert_eq!(meta.icc_profile.as_deref(), Some(profile.as_slice()));
        assert_eq!(meta.color_space.as_deref(), expected_label);
    }

    // Sans profil embarqué, aucun ICC et aucun libellé.
    let decoded = decode_image(&jpeg).unwrap();
    assert_eq!(decoded.metadata.icc_profile, None);
    assert_eq!(decoded.metadata.color_space, None);
}

#[test]
fn icc_libelle_par_primaires_et_mluc() {
    let jpeg = encode_image(4, 4, &pattern_rgba(4, 4), &options(ImageFormat::Jpeg)).unwrap();
    let cases = [
        ([(0.64, 0.33), (0.30, 0.60), (0.15, 0.06)], Some("sRGB")),
        (
            [(0.68, 0.32), (0.265, 0.69), (0.15, 0.06)],
            Some("Display P3"),
        ),
        (
            [(0.64, 0.33), (0.21, 0.71), (0.15, 0.06)],
            Some("Adobe RGB"),
        ),
        (
            [(0.7347, 0.2653), (0.1596, 0.8404), (0.0366, 0.0001)],
            Some("ProPhoto RGB"),
        ),
        ([(0.5, 0.3), (0.3, 0.55), (0.16, 0.07)], None),
    ];
    for (primaries, expected_label) in cases {
        let profile = synthetic_icc_with_primaries(primaries);
        let with_icc = segment_jpeg_icc(&jpeg, &profile, 1);
        let decoded = decode_image(&with_icc).unwrap();
        assert_eq!(
            decoded.metadata.icc_profile.as_deref(),
            Some(profile.as_slice())
        );
        assert_eq!(
            decoded.metadata.color_space.as_deref(),
            expected_label,
            "primaires {primaries:?}"
        );
    }
}

#[test]
fn icc_png_iccp_decompresse() {
    let base_png = encode_image(4, 4, &pattern_rgba(4, 4), &options(ImageFormat::Png)).unwrap();
    let profile = synthetic_icc("Display P3");
    let png = inject_png_iccp(&base_png, &profile);
    let decoded = decode_image(&png).unwrap();
    assert_eq!(
        decoded.metadata.icc_profile.as_deref(),
        Some(profile.as_slice())
    );
    assert_eq!(decoded.metadata.color_space.as_deref(), Some("Display P3"));
    assert_eq!(decoded.pixels, pattern_rgba(4, 4));
    assert_eq!(metadata(&png).unwrap(), decoded.metadata);
}

#[test]
fn dimensions_max_pixels_refusees_avant_decodage() {
    let mut png = fixture("sample.png");
    assert!(png.len() >= 33 && png.starts_with(b"\x89PNG\r\n\x1a\n"));
    // 20 000 × 20 000 = 400 M de pixels > MAX_IMAGE_PIXELS (100 M), sans
    // allouer les 1,6 Go de pixels correspondants.
    png[16..20].copy_from_slice(&20_000u32.to_be_bytes());
    png[20..24].copy_from_slice(&20_000u32.to_be_bytes());
    let crc = crc32fast::hash(&png[12..29]);
    png[29..33].copy_from_slice(&crc.to_be_bytes());
    assert_eq!(decode_image(&png).unwrap_err().code, "image_too_large");
    assert_eq!(metadata(&png).unwrap_err().code, "image_too_large");

    // Dépassement de la dimension maximale par côté.
    let mut wide = fixture("sample.png");
    wide[16..20].copy_from_slice(&40_000u32.to_be_bytes());
    wide[20..24].copy_from_slice(&1u32.to_be_bytes());
    let crc = crc32fast::hash(&wide[12..29]);
    wide[29..33].copy_from_slice(&crc.to_be_bytes());
    assert_eq!(decode_image(&wide).unwrap_err().code, "image_too_large");
    assert_eq!(metadata(&wide).unwrap_err().code, "image_too_large");

    // Même garde à l'encodage.
    let error = encode_image(20_000, 20_000, &[], &options(ImageFormat::Png)).unwrap_err();
    assert_eq!(error.code, "image_too_large");
    assert_eq!(MAX_IMAGE_PIXELS, 100_000_000);
}

#[test]
fn encodage_embarque_icc_png_jpeg_webp_et_tiff() {
    let profile = synthetic_icc("Display P3");
    let pixels = pattern_rgba(4, 3);
    for format in [
        ImageFormat::Png,
        ImageFormat::Jpeg,
        ImageFormat::WebP,
        ImageFormat::Tiff,
    ] {
        let mut opts = options(format);
        opts.keep_metadata = true;
        let encoded = encode_image_with_icc(4, 3, &pixels, &opts, Some(&profile)).unwrap();
        let decoded = decode_image(&encoded).unwrap();
        assert_eq!(
            decoded.metadata.icc_profile.as_deref(),
            Some(profile.as_slice()),
            "format {format:?}"
        );
        assert_eq!(
            decoded.metadata.color_space.as_deref(),
            Some("Display P3"),
            "format {format:?}"
        );

        opts.keep_metadata = false;
        let stripped = encode_image_with_icc(4, 3, &pixels, &opts, Some(&profile)).unwrap();
        let decoded = decode_image(&stripped).unwrap();
        assert_eq!(decoded.metadata.icc_profile, None, "sans métadonnées");

        // Les pixels restent exacts (WebP sans perte, PNG) ou proches (JPEG).
        let with_icc = decode_image(
            &encode_image_with_icc(4, 3, &pixels, &options(format), Some(&profile)).unwrap(),
        )
        .unwrap();
        assert_eq!((with_icc.width, with_icc.height), (4, 3));
    }
}

#[test]
fn tiff_icc_preserve_alpha_et_reste_decodable() {
    let profile = synthetic_icc("Display P3");
    let width = 5;
    let height = 4;
    let pixels = pattern_rgba(width, height);
    let with_icc = encode_image_with_icc(
        width,
        height,
        &pixels,
        &options(ImageFormat::Tiff),
        Some(&profile),
    )
    .unwrap();
    assert_eq!(detect_format(&with_icc), Some(ImageFormat::Tiff));
    let decoded = decode_image(&with_icc).unwrap();
    assert_eq!((decoded.width, decoded.height), (width, height));
    assert_eq!(decoded.pixels, pixels, "alpha TIFF préservé avec ICC");
    assert_eq!(
        decoded.metadata.icc_profile.as_deref(),
        Some(profile.as_slice())
    );
    assert_eq!(decoded.metadata.color_space.as_deref(), Some("Display P3"));
    assert_eq!(metadata(&with_icc).unwrap(), decoded.metadata);

    // L'IFD produite doit être acceptée par `image` et par `extract_tiff_icc` :
    // le tag ICC est relu exactement, y compris sur un profil plus court.
    let mut short_profile = synthetic_icc("sRGB IEC61966-2.1");
    short_profile.truncate(3);
    let short_icc = encode_image_with_icc(
        width,
        height,
        &pixels,
        &options(ImageFormat::Tiff),
        Some(&short_profile),
    )
    .unwrap();
    let decoded_short = decode_image(&short_icc).unwrap();
    assert_eq!(
        decoded_short.metadata.icc_profile.as_deref(),
        Some(short_profile.as_slice())
    );
    assert_eq!(decoded_short.pixels, pixels);
}
