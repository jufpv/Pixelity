//! Écriture PSD (P2.1/P2.2/P2.3 socle) : en-tête RGB 8 bits, ressources,
//! calques raster RLE, masques, groupes, noms Unicode et image fusionnée.

use super::rle::encode_row;
use super::{
    blend_key_from_label, rgba_len, too_large_psd, validate_dimensions, validate_layer_size,
    PsdDocument, PsdLayer, PsdSectionDivider, PSD_SIGNATURE,
};
use crate::{IoError, IoResult};

fn push_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn push_i32(out: &mut Vec<u8>, value: i32) {
    out.extend_from_slice(&value.to_be_bytes());
}

/// Encode un canal monochrome en RLE PSD (compression 1 + longueurs + données).
fn encode_rle_channel(channel: &[u8], width: u32, height: u32) -> IoResult<Vec<u8>> {
    let row_len = width as usize;
    let mut counts = Vec::with_capacity(height as usize * 2);
    let mut data = Vec::new();
    for y in 0..height as usize {
        let start = y * row_len;
        let row = &channel[start..start + row_len];
        let encoded = encode_row(row);
        let len = u16::try_from(encoded.len())
            .map_err(|_| too_large_psd("Ligne RLE PSD trop longue."))?;
        push_u16(&mut counts, len);
        data.extend_from_slice(&encoded);
    }
    let mut out = Vec::with_capacity(2 + counts.len() + data.len());
    push_u16(&mut out, 1);
    out.extend_from_slice(&counts);
    out.extend_from_slice(&data);
    Ok(out)
}

fn extract_channel(pixels: &[u8], offset: usize) -> Vec<u8> {
    pixels.chunks_exact(4).map(|pixel| pixel[offset]).collect()
}

fn encode_layer_channel(
    pixels: &[u8],
    offset: usize,
    width: u32,
    height: u32,
) -> IoResult<Vec<u8>> {
    let channel = extract_channel(pixels, offset);
    encode_rle_channel(&channel, width, height)
}

fn resource_block(id: u16, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(12 + data.len() + 1);
    out.extend_from_slice(b"8BIM");
    push_u16(&mut out, id);
    // Nom Pascal vide : octet longueur 0 + remplissage pair.
    out.push(0);
    out.push(0);
    push_u32(&mut out, data.len() as u32);
    out.extend_from_slice(data);
    if data.len() % 2 == 1 {
        out.push(0);
    }
    out
}

fn resolution_resource(resolution: f32) -> Vec<u8> {
    let dpi = if resolution.is_finite() && resolution > 0.0 {
        resolution
    } else {
        72.0
    };
    let fixed = (dpi * 65536.0).round().clamp(0.0, u32::MAX as f32) as u32;
    let mut out = Vec::with_capacity(16);
    push_u32(&mut out, fixed);
    push_u16(&mut out, 1);
    push_u16(&mut out, 1);
    push_u32(&mut out, fixed);
    push_u16(&mut out, 1);
    push_u16(&mut out, 1);
    out
}

fn encode_pascal_name(name: &str) -> Vec<u8> {
    let bytes: Vec<u8> = name
        .as_bytes()
        .iter()
        .copied()
        .map(|byte| {
            if byte.is_ascii() && byte >= 0x20 {
                byte
            } else {
                b'?'
            }
        })
        .take(255)
        .collect();
    let mut out = Vec::with_capacity(1 + bytes.len());
    out.push(bytes.len() as u8);
    out.extend_from_slice(&bytes);
    while out.len() % 4 != 0 {
        out.push(0);
    }
    out
}

fn encode_luni(name: &str) -> Vec<u8> {
    let units: Vec<u16> = name.encode_utf16().collect();
    let mut payload = Vec::with_capacity(4 + units.len() * 2);
    push_u32(&mut payload, units.len() as u32);
    for unit in units {
        push_u16(&mut payload, unit);
    }
    let mut out = Vec::with_capacity(12 + payload.len() + 1);
    out.extend_from_slice(b"8BIM");
    out.extend_from_slice(b"luni");
    push_u32(&mut out, payload.len() as u32);
    out.extend_from_slice(&payload);
    if payload.len() % 2 == 1 {
        out.push(0);
    }
    out
}

fn encode_lsct(divider: PsdSectionDivider) -> Vec<u8> {
    let mut out = Vec::with_capacity(16);
    out.extend_from_slice(b"8BIM");
    out.extend_from_slice(b"lsct");
    push_u32(&mut out, 4);
    push_u32(&mut out, divider.code());
    out
}

fn encode_mask_data(layer: &PsdLayer) -> Vec<u8> {
    let Some(mask) = &layer.mask else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(20);
    let top = mask.top;
    let left = mask.left;
    let bottom = mask.top.saturating_add(mask.height as i32);
    let right = mask.left.saturating_add(mask.width as i32);
    push_i32(&mut out, top);
    push_i32(&mut out, left);
    push_i32(&mut out, bottom);
    push_i32(&mut out, right);
    out.push(0); // couleur par défaut
    let mut flags = 0u8;
    if mask.disabled {
        flags |= 0x02;
    }
    if mask.inverted {
        flags |= 0x04;
    }
    out.push(flags);
    out.extend_from_slice(&[0, 0]);
    out
}

/// Sérialise un document en octets PSD v1 RGB 8 bits.
pub fn write_psd(document: &PsdDocument) -> IoResult<Vec<u8>> {
    validate_dimensions(document.width, document.height, document.layers.len())?;
    if document.composite.len() != rgba_len(document.width, document.height)? {
        return Err(IoError::new(
            "invalid_psd",
            "Image fusionnée PSD de taille incohérente.",
        ));
    }
    if document.layers.len() > i16::MAX as usize {
        return Err(too_large_psd("Trop de calques pour un PSD."));
    }

    let composite_has_alpha = document
        .composite
        .chunks_exact(4)
        .any(|pixel| pixel[3] != 255);
    let mut out = Vec::new();
    // En-tête PSD.
    out.extend_from_slice(PSD_SIGNATURE);
    push_u16(&mut out, 1);
    out.extend_from_slice(&[0u8; 6]);
    // 4 canaux si le composite porte une transparence (R, G, B, alpha).
    push_u16(&mut out, if composite_has_alpha { 4 } else { 3 });
    push_u32(&mut out, document.height);
    push_u32(&mut out, document.width);
    push_u16(&mut out, 8);
    push_u16(&mut out, 3); // mode RVB

    // Données de mode couleur (vides en RVB).
    push_u32(&mut out, 0);

    // Ressources d'image : ICC puis résolution.
    let mut resources = Vec::new();
    if let Some(icc) = document.icc_profile.as_ref().filter(|icc| !icc.is_empty()) {
        resources.extend(resource_block(1039, icc));
    }
    resources.extend(resource_block(
        1005,
        &resolution_resource(document.resolution),
    ));
    push_u32(&mut out, resources.len() as u32);
    out.extend_from_slice(&resources);

    // Calques + masques.
    let mut layer_info = Vec::new();
    if document.layers.is_empty() {
        // Section vide : longueur nulle.
    } else {
        // Compte négatif : le premier canal alpha du composite contient les
        // données de transparence de l'image fusionnée (spécification PSD).
        let layer_count = document.layers.len() as i16;
        push_u16(
            &mut layer_info,
            if composite_has_alpha {
                layer_count.wrapping_neg() as u16
            } else {
                layer_count as u16
            },
        );
        let mut channel_blobs: Vec<Vec<Vec<u8>>> = Vec::with_capacity(document.layers.len());
        for layer in &document.layers {
            validate_layer_size(layer.width, layer.height)?;
            if let Some(mask) = &layer.mask {
                validate_layer_size(mask.width, mask.height)?;
                if mask.pixels.len() != mask.width as usize * mask.height as usize {
                    return Err(IoError::new(
                        "invalid_psd",
                        "Masque PSD de taille incohérente.",
                    ));
                }
            }
            if layer.pixels.len() != rgba_len(layer.width, layer.height)? {
                return Err(IoError::new(
                    "invalid_psd",
                    "Pixels de calque PSD de taille incohérente.",
                ));
            }
            let mut channels: Vec<(i16, Vec<u8>)> = Vec::new();
            if let Some(mask) = &layer.mask {
                channels.push((
                    -2,
                    encode_rle_channel(&mask.pixels, mask.width, mask.height)?,
                ));
            }
            channels.push((
                -1,
                encode_layer_channel(&layer.pixels, 3, layer.width, layer.height)?,
            ));
            channels.push((
                0,
                encode_layer_channel(&layer.pixels, 0, layer.width, layer.height)?,
            ));
            channels.push((
                1,
                encode_layer_channel(&layer.pixels, 1, layer.width, layer.height)?,
            ));
            channels.push((
                2,
                encode_layer_channel(&layer.pixels, 2, layer.width, layer.height)?,
            ));
            let blob_lengths: Vec<u32> =
                channels.iter().map(|(_, data)| data.len() as u32).collect();
            let width = layer.width as i32;
            let height = layer.height as i32;
            let bottom = layer.top.saturating_add(height);
            let right = layer.left.saturating_add(width);
            push_i32(&mut layer_info, layer.top);
            push_i32(&mut layer_info, layer.left);
            push_i32(&mut layer_info, bottom);
            push_i32(&mut layer_info, right);
            push_u16(&mut layer_info, channels.len() as u16);
            for ((id, _), &len) in channels.iter().zip(blob_lengths.iter()) {
                push_u16(&mut layer_info, *id as u16);
                push_u32(&mut layer_info, len);
            }
            layer_info.extend_from_slice(b"8BIM");
            let blend = blend_key_from_label(&layer.blend);
            layer_info.extend_from_slice(&blend);
            layer_info.push((layer.opacity.clamp(0.0, 1.0) * 255.0).round() as u8);
            layer_info.push(u8::from(layer.clipping));
            let mut flags = 0u8;
            if layer.lock_transparency {
                flags |= 0x01;
            }
            // Drapeau PSD bit 1 : masqué quand il est activé (0 = visible).
            if !layer.visible {
                flags |= 0x02;
            }
            flags |= 0x08;
            layer_info.push(flags);
            layer_info.push(0);

            // Données extra : masque, plages, nom Pascal, puis blocs additionnels.
            let mut extra = Vec::new();
            let mask_data = encode_mask_data(layer);
            push_u32(&mut extra, mask_data.len() as u32);
            extra.extend_from_slice(&mask_data);
            push_u32(&mut extra, 0); // blending ranges
            extra.extend_from_slice(&encode_pascal_name(&layer.name));
            extra.extend_from_slice(&encode_luni(&layer.name));
            if let Some(divider) = layer.section_divider {
                extra.extend_from_slice(&encode_lsct(divider));
            }
            push_u32(&mut layer_info, extra.len() as u32);
            layer_info.extend_from_slice(&extra);
            channel_blobs.push(channels.into_iter().map(|(_, data)| data).collect());
        }
        for layer_channels in channel_blobs {
            for blob in layer_channels {
                layer_info.extend_from_slice(&blob);
            }
        }
        if layer_info.len() % 2 == 1 {
            layer_info.push(0);
        }
    }

    let mut layer_and_mask = Vec::new();
    if document.layers.is_empty() {
        push_u32(&mut layer_and_mask, 0);
    } else {
        push_u32(&mut layer_and_mask, layer_info.len() as u32);
        layer_and_mask.extend_from_slice(&layer_info);
    }
    push_u32(&mut layer_and_mask, 0); // informations de masque global
    push_u32(&mut out, layer_and_mask.len() as u32);
    out.extend_from_slice(&layer_and_mask);

    // Image fusionnée : RLE sur 3 canaux RGB, ou 4 avec l'alpha fusionné.
    let mut composite_channels = vec![
        extract_channel(&document.composite, 0),
        extract_channel(&document.composite, 1),
        extract_channel(&document.composite, 2),
    ];
    if composite_has_alpha {
        composite_channels.push(extract_channel(&document.composite, 3));
    }
    let mut counts = Vec::with_capacity(document.height as usize * composite_channels.len() * 2);
    let mut data = Vec::new();
    for channel in &composite_channels {
        let row_len = document.width as usize;
        for y in 0..document.height as usize {
            let row = &channel[y * row_len..(y + 1) * row_len];
            let encoded = encode_row(row);
            let len = u16::try_from(encoded.len())
                .map_err(|_| too_large_psd("Ligne RLE PSD trop longue pour l'image fusionnée."))?;
            push_u16(&mut counts, len);
            data.extend_from_slice(&encoded);
        }
    }
    push_u16(&mut out, 1); // compression RLE
    out.extend_from_slice(&counts);
    out.extend_from_slice(&data);
    Ok(out)
}
