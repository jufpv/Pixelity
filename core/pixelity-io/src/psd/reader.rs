//! Lecture PSD robuste : en-tête, ressources, calques (Raw/RLE/ZIP et
//! prédiction), groupes, masques et image fusionnée.

use std::io::Read;

use flate2::read::ZlibDecoder;

use super::descriptor::{
    parse_descriptor_scalars, parse_gradient_fill_descriptor, parse_solid_color_descriptor,
};
use super::rle::decode_row;
use super::{
    blend_label_from_key, corrupt_psd, invalid_psd, too_large_psd, unsupported_psd,
    validate_dimensions, validate_layer_size, PsdBlackWhiteData, PsdChannelMixerData,
    PsdColorBalanceData, PsdCurvesData, PsdExposureData, PsdFile, PsdGradientFillData, PsdHslData,
    PsdLayer, PsdLayerMask, PsdResource, PsdSectionDivider, PsdVibranceData,
    MAX_PSD_DECOMPRESSED_BYTES, MAX_PSD_LAYERS, PSD_SIGNATURE,
};
use crate::{IoError, IoResult};

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    fn read_exact(&mut self, len: usize) -> IoResult<&'a [u8]> {
        let end = self
            .pos
            .checked_add(len)
            .filter(|end| *end <= self.data.len())
            .ok_or_else(|| corrupt_psd("Fichier PSD tronqué."))?;
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn skip(&mut self, len: usize) -> IoResult<()> {
        self.read_exact(len).map(|_| ())
    }

    fn read_u8(&mut self) -> IoResult<u8> {
        Ok(self.read_exact(1)?[0])
    }

    fn read_u16(&mut self) -> IoResult<u16> {
        let bytes = self.read_exact(2)?;
        Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    fn read_i16(&mut self) -> IoResult<i16> {
        Ok(self.read_u16()? as i16)
    }

    fn read_u32(&mut self) -> IoResult<u32> {
        let bytes = self.read_exact(4)?;
        Ok(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn read_i32(&mut self) -> IoResult<i32> {
        Ok(self.read_u32()? as i32)
    }

    fn sub_reader(&mut self, len: usize) -> IoResult<Reader<'a>> {
        Ok(Reader::new(self.read_exact(len)?))
    }
}

fn consume_budget(budget: &mut u64, bytes: u64) -> IoResult<()> {
    *budget = budget
        .checked_sub(bytes)
        .ok_or_else(|| too_large_psd("Budget décompressé PSD dépassé."))?;
    Ok(())
}

fn decode_rle_rows(
    counts: &[u16],
    data: &[u8],
    width: u32,
    rows: u32,
    bytes_per_sample: usize,
) -> IoResult<Vec<u8>> {
    let row_len = (width as usize)
        .checked_mul(bytes_per_sample)
        .ok_or_else(|| too_large_psd("Ligne RLE PSD débordante."))?;
    let total = row_len
        .checked_mul(rows as usize)
        .ok_or_else(|| too_large_psd("Canal PSD trop grand."))?;
    let mut out = Vec::with_capacity(total);
    let mut pos = 0usize;
    for &count in counts.iter().take(rows as usize) {
        let len = count as usize;
        let end = pos
            .checked_add(len)
            .filter(|end| *end <= data.len())
            .ok_or_else(|| corrupt_psd("Données RLE PSD tronquées."))?;
        let row = decode_row(&data[pos..end], row_len)?;
        out.extend_from_slice(&row);
        pos = end;
    }
    if out.len() != total {
        return Err(corrupt_psd("Canal RLE PSD incomplet."));
    }
    Ok(out)
}

fn inflate(data: &[u8], expected: usize, what: &str) -> IoResult<Vec<u8>> {
    let decoder = ZlibDecoder::new(data);
    let mut limited = decoder.take(expected as u64 + 1);
    let mut out = Vec::with_capacity(expected.min(1024 * 1024));
    limited
        .read_to_end(&mut out)
        .map_err(|error| corrupt_psd(format!("Flux ZIP PSD {what} illisible : {error}")))?;
    if out.len() < expected {
        return Err(corrupt_psd(format!(
            "Flux ZIP PSD {what} trop court ({} < {expected}).",
            out.len()
        )));
    }
    if out.len() > expected {
        return Err(corrupt_psd(format!(
            "Flux ZIP PSD {what} plus long que prévu."
        )));
    }
    Ok(out)
}

fn undo_prediction(data: &mut [u8], width: u32, rows: u32, bytes_per_sample: usize) {
    let row_len = width as usize * bytes_per_sample;
    if row_len == 0 {
        return;
    }
    for row in 0..rows as usize {
        let start = row * row_len;
        if start + row_len > data.len() {
            break;
        }
        match bytes_per_sample {
            1 => {
                for x in 1..width as usize {
                    data[start + x] = data[start + x].wrapping_add(data[start + x - 1]);
                }
            }
            2 => {
                for x in 1..width as usize {
                    let previous = start + (x - 1) * 2;
                    let current = start + x * 2;
                    let prev = u16::from_be_bytes([data[previous], data[previous + 1]]);
                    let cur = u16::from_be_bytes([data[current], data[current + 1]]);
                    let sum = cur.wrapping_add(prev).to_be_bytes();
                    data[current] = sum[0];
                    data[current + 1] = sum[1];
                }
            }
            4 => {
                for x in 1..width as usize {
                    let previous = start + (x - 1) * 4;
                    let current = start + x * 4;
                    let prev = u32::from_be_bytes([
                        data[previous],
                        data[previous + 1],
                        data[previous + 2],
                        data[previous + 3],
                    ]);
                    let cur = u32::from_be_bytes([
                        data[current],
                        data[current + 1],
                        data[current + 2],
                        data[current + 3],
                    ]);
                    let sum = cur.wrapping_add(prev).to_be_bytes();
                    data[current..current + 4].copy_from_slice(&sum);
                }
            }
            _ => {}
        }
    }
}

/// Convertit un canal PSD 8/16/32 bits en échantillons 8 bits (octet de poids
/// fort, troncature documentée).
fn channel_to_8bit(data: Vec<u8>, bytes_per_sample: usize) -> Vec<u8> {
    if bytes_per_sample == 1 {
        return data;
    }
    data.chunks_exact(bytes_per_sample)
        .map(|sample| sample[0])
        .collect()
}

fn depth_bytes(bit_depth: u16) -> IoResult<usize> {
    match bit_depth {
        8 => Ok(1),
        16 => Ok(2),
        32 => Ok(4),
        other => Err(unsupported_psd(format!(
            "Profondeur PSD {other} bits non prise en charge."
        ))),
    }
}

fn decode_channel_block(
    block: &[u8],
    width: u32,
    height: u32,
    bit_depth: u16,
    budget: &mut u64,
) -> IoResult<Vec<u8>> {
    if block.len() < 2 {
        return Err(corrupt_psd("Canal PSD sans méthode de compression."));
    }
    let compression = u16::from_be_bytes([block[0], block[1]]);
    let payload = &block[2..];
    let bps = depth_bytes(bit_depth)?;
    let samples = width as usize * height as usize;
    let bytes = samples
        .checked_mul(bps)
        .ok_or_else(|| too_large_psd("Canal PSD trop grand."))?;
    consume_budget(budget, bytes as u64)?;
    let decoded = match compression {
        0 => {
            if payload.len() < bytes {
                return Err(corrupt_psd("Canal PSD brut tronqué."));
            }
            payload[..bytes].to_vec()
        }
        1 => {
            let counts_len = height as usize * 2;
            if payload.len() < counts_len {
                return Err(corrupt_psd("Longueurs de lignes RLE PSD tronquées."));
            }
            let counts: Vec<u16> = payload[..counts_len]
                .chunks_exact(2)
                .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
                .collect();
            decode_rle_rows(&counts, &payload[counts_len..], width, height, bps)?
        }
        2 | 3 => {
            let mut data = inflate(payload, bytes, "de calque")?;
            if compression == 3 {
                undo_prediction(&mut data, width, height, bps);
            }
            data
        }
        other => {
            return Err(unsupported_psd(format!(
                "Compression de canal PSD inconnue : {other}."
            )));
        }
    };
    Ok(channel_to_8bit(decoded, bps))
}

fn parse_resolution(data: &[u8]) -> Option<f32> {
    if data.len() < 16 {
        return None;
    }
    let hres = u32::from_be_bytes([data[0], data[1], data[2], data[3]]) as f64 / 65536.0;
    let h_unit = u16::from_be_bytes([data[4], data[5]]);
    let value = match h_unit {
        1 => hres,
        2 => hres * 2.54,
        _ => return None,
    };
    (value > 0.0 && value < 100_000.0).then_some(value as f32)
}

fn parse_resources(reader: &mut Reader<'_>) -> IoResult<(Vec<PsdResource>, Option<Vec<u8>>, f32)> {
    let length = reader.read_u32()? as usize;
    let mut sub = reader.sub_reader(length)?;
    let mut resources = Vec::new();
    let mut icc = None;
    let mut resolution = 72.0f32;
    while sub.remaining() >= 12 {
        let signature = sub.read_exact(4)?;
        if signature != b"8BIM" {
            // Certaines ressources utilisent une signature alternative : on
            // s'arrête proprement sans consommer le reste.
            break;
        }
        let id = sub.read_u16()?;
        let name_len = sub.read_u8()? as usize;
        let name_bytes = sub.read_exact(name_len)?;
        let name = String::from_utf8_lossy(name_bytes)
            .trim_end_matches('\0')
            .to_string();
        if (1 + name_len) % 2 == 1 {
            sub.skip(1)?;
        }
        let size = sub.read_u32()? as usize;
        let data = sub.read_exact(size)?.to_vec();
        if size % 2 == 1 && sub.remaining() > 0 {
            sub.skip(1)?;
        }
        if id == 1039 && !data.is_empty() {
            icc = Some(data.clone());
        } else if id == 1005 {
            if let Some(dpi) = parse_resolution(&data) {
                resolution = dpi;
            }
        }
        resources.push(PsdResource { id, name, data });
    }
    Ok((resources, icc, resolution))
}

fn read_pascal_padded4(reader: &mut Reader<'_>) -> IoResult<String> {
    let len = reader.read_u8()? as usize;
    let bytes = reader.read_exact(len)?;
    let consumed = 1 + len;
    let pad = (4 - consumed % 4) % 4;
    if pad > 0 {
        reader.skip(pad)?;
    }
    Ok(bytes
        .iter()
        .map(|&byte| byte as char)
        .collect::<String>()
        .trim_end_matches('\0')
        .to_string())
}

fn read_luni(data: &[u8]) -> Option<String> {
    if data.len() < 4 {
        return None;
    }
    let count = u32::from_be_bytes([data[0], data[1], data[2], data[3]]) as usize;
    let bytes = count.checked_mul(2)?;
    if data.len() < 4 + bytes {
        return None;
    }
    let mut units = Vec::with_capacity(count);
    for pair in data[4..4 + bytes].chunks_exact(2) {
        units.push(u16::from_be_bytes([pair[0], pair[1]]));
    }
    let mut text = String::from_utf16_lossy(&units);
    while text.ends_with('\0') {
        text.pop();
    }
    Some(text)
}

struct RawLayerRecord {
    name: String,
    left: i32,
    top: i32,
    width: u32,
    height: u32,
    channels: Vec<(i16, u32)>,
    blend: String,
    opacity: f32,
    visible: bool,
    clipping: bool,
    lock_transparency: bool,
    section_divider: Option<PsdSectionDivider>,
    mask_meta: Option<(PsdLayerMask, Option<u8>)>,
    features: Vec<String>,
    solid_fill: Option<[u8; 4]>,
    psd_levels: Option<[[f32; 5]; 4]>,
    psd_color_balance: Option<PsdColorBalanceData>,
    psd_hsl: Option<PsdHslData>,
    psd_curves: Option<PsdCurvesData>,
    psd_vibrance: Option<PsdVibranceData>,
    psd_black_white: Option<PsdBlackWhiteData>,
    psd_channel_mixer: Option<PsdChannelMixerData>,
    psd_exposure: Option<PsdExposureData>,
    psd_gradient_fill: Option<PsdGradientFillData>,
    psd_posterize: Option<u16>,
    psd_threshold: Option<u16>,
}

fn parse_exposure(payload: &[u8]) -> Option<PsdExposureData> {
    if payload.len() < 14 {
        return None;
    }
    let read_f32 = |offset: usize| -> f32 {
        f32::from_be_bytes([
            payload[offset],
            payload[offset + 1],
            payload[offset + 2],
            payload[offset + 3],
        ])
    };
    let exposure = read_f32(2);
    let offset = read_f32(6);
    let gamma = read_f32(10);
    if !exposure.is_finite() || !offset.is_finite() || !gamma.is_finite() {
        return None;
    }
    Some(PsdExposureData {
        exposure,
        offset,
        gamma: if gamma > 0.0 { gamma } else { 1.0 },
    })
}

fn parse_channel_mixer(payload: &[u8]) -> Option<PsdChannelMixerData> {
    if payload.len() < 14 {
        return None;
    }
    let version = u16::from_be_bytes([payload[0], payload[1]]);
    if version != 1 {
        return None;
    }
    let monochrome = u16::from_be_bytes([payload[2], payload[3]]) != 0;
    let values_count = (payload.len() - 4) / 2;
    let read = |index: usize| -> i16 {
        let offset = 4 + index * 2;
        i16::from_be_bytes([payload[offset], payload[offset + 1]])
    };
    let mut rows = [[1.0f32, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for (row_index, row) in rows.iter_mut().enumerate() {
        for (col_index, value) in row.iter_mut().enumerate() {
            let flat = row_index * 5 + col_index;
            if flat < values_count {
                *value = (read(flat) as f32 / 100.0).clamp(-4.0, 4.0);
            }
        }
    }
    Some(PsdChannelMixerData { monochrome, rows })
}

fn parse_black_white(payload: &[u8]) -> Option<PsdBlackWhiteData> {
    let scalars = parse_descriptor_scalars(payload)?;
    let keys: [&[u8]; 6] = [b"Rd  ", b"Yllw", b"Grn ", b"Cyn ", b"Bl  ", b"Mgnt"];
    let mut ranges = [0.0f32; 6];
    let mut found = false;
    let mut use_tint = false;
    for (key, value) in scalars {
        if let Some(index) = keys
            .iter()
            .position(|candidate| *candidate == key.as_slice())
        {
            ranges[index] = ((value as f32 - 50.0) / 100.0).clamp(-1.0, 1.0);
            found = true;
        } else if key.as_slice() == b"useTint" {
            use_tint = value >= 0.5;
        }
    }
    if !found {
        return None;
    }
    Some(PsdBlackWhiteData { ranges, use_tint })
}

fn parse_vibrance(payload: &[u8]) -> Option<PsdVibranceData> {
    let scalars = parse_descriptor_scalars(payload)?;
    let mut vibrance = 0.0f64;
    let mut saturation = 0.0f64;
    let mut found = false;
    for (key, value) in scalars {
        match key.as_slice() {
            b"vibrance" => {
                vibrance = value;
                found = true;
            }
            b"Strt" => {
                saturation = value;
                found = true;
            }
            _ => {}
        }
    }
    if !found {
        return None;
    }
    Some(PsdVibranceData {
        vibrance: vibrance as f32 / 100.0,
        saturation: saturation as f32 / 100.0,
    })
}

fn parse_hsl(payload: &[u8]) -> Option<PsdHslData> {
    if payload.len() < 100 {
        return None;
    }
    let version = u16::from_be_bytes([payload[0], payload[1]]);
    if version != 2 {
        return None;
    }
    let read_i16 =
        |offset: usize| -> i16 { i16::from_be_bytes([payload[offset], payload[offset + 1]]) };
    let colorize = payload[2] != 0;
    let triple = |base: usize| -> [f32; 3] {
        let hue = read_i16(base) as f32;
        let saturation = (read_i16(base + 2) as f32 / 100.0).clamp(-1.0, 1.0);
        let luminance = (read_i16(base + 4) as f32 / 100.0).clamp(-1.0, 1.0);
        [hue.clamp(-180.0, 180.0), saturation, luminance]
    };
    let master = triple(10);
    let mut ranges = [[0.0f32; 3]; 6];
    for (index, range) in ranges.iter_mut().enumerate() {
        *range = triple(16 + index * 14 + 8);
    }
    Some(PsdHslData {
        master,
        ranges,
        colorize,
    })
}

fn parse_curves(payload: &[u8]) -> Option<PsdCurvesData> {
    if payload.len() < 7 || payload[0] != 0 {
        return None;
    }
    let version = u16::from_be_bytes([payload[1], payload[2]]);
    let count_map = u32::from_be_bytes([payload[3], payload[4], payload[5], payload[6]]);
    if version != 1 && version != 4 {
        return None;
    }
    let count = if version == 1 {
        count_map.count_ones() as usize
    } else {
        count_map as usize
    };
    if count > 32 {
        return None;
    }
    let mut pos = 7usize;
    let mut data_curves: Vec<Vec<(f32, f32)>> = Vec::with_capacity(count);
    let read_u16 = |payload: &[u8], offset: usize| -> Option<u16> {
        let end = offset.checked_add(2)?;
        if end > payload.len() {
            return None;
        }
        Some(u16::from_be_bytes([payload[offset], payload[end - 1]]))
    };
    for _ in 0..count {
        let point_count = read_u16(payload, pos)? as usize;
        pos += 2;
        if point_count > 64 {
            return None;
        }
        let mut points = Vec::with_capacity(point_count);
        for _ in 0..point_count {
            let y = read_u16(payload, pos)? as f32 / 255.0;
            let x = read_u16(payload, pos + 2)? as f32 / 255.0;
            pos += 4;
            points.push((x.clamp(0.0, 1.0), y.clamp(0.0, 1.0)));
        }
        data_curves.push(points);
    }
    let mut channels: [Vec<(f32, f32)>; 4] = Default::default();
    let mut used_extra = false;
    if version == 1 && payload.len() >= pos + 10 && &payload[pos..pos + 4] == b"Crv " {
        let extra_count = u32::from_be_bytes([
            payload[pos + 6],
            payload[pos + 7],
            payload[pos + 8],
            payload[pos + 9],
        ]) as usize;
        pos += 10;
        if extra_count <= 32 {
            let mut parsed_extra = 0usize;
            for _ in 0..extra_count {
                let channel_id = read_u16(payload, pos)? as usize;
                let point_count = read_u16(payload, pos + 2)? as usize;
                pos += 4;
                if point_count > 64 {
                    return None;
                }
                let mut points = Vec::with_capacity(point_count);
                for _ in 0..point_count {
                    let y = read_u16(payload, pos)? as f32 / 255.0;
                    let x = read_u16(payload, pos + 2)? as f32 / 255.0;
                    pos += 4;
                    points.push((x.clamp(0.0, 1.0), y.clamp(0.0, 1.0)));
                }
                if channel_id < 4 {
                    channels[channel_id] = points;
                    parsed_extra += 1;
                }
            }
            used_extra = parsed_extra > 0;
        }
    }
    if !used_extra {
        if version == 4 {
            for (index, points) in data_curves.into_iter().take(4).enumerate() {
                channels[index] = points;
            }
        } else {
            let bit_channels: Vec<usize> = (0..32usize)
                .filter(|channel| count_map >> channel & 1 != 0)
                .collect();
            for (data_index, channel) in bit_channels.into_iter().enumerate() {
                if let Some(points) = data_curves.get(data_index) {
                    if let Some(slot) = channels.get_mut(channel) {
                        *slot = points.clone();
                    }
                }
            }
        }
    }
    if channels.iter().all(Vec::is_empty) {
        return None;
    }
    Some(PsdCurvesData { channels })
}

fn parse_color_balance(payload: &[u8]) -> Option<PsdColorBalanceData> {
    if payload.len() < 19 {
        return None;
    }
    let mut ranges = [[0.0f32; 3]; 3];
    for (range_index, range) in ranges.iter_mut().enumerate() {
        for (component_index, value) in range.iter_mut().enumerate() {
            let offset = (range_index * 3 + component_index) * 2;
            let raw = i16::from_be_bytes([payload[offset], payload[offset + 1]]);
            *value = (raw as f32 / 100.0).clamp(-1.0, 1.0);
        }
    }
    let preserve_luminosity = payload[18] != 0;
    Some(PsdColorBalanceData {
        ranges,
        preserve_luminosity,
    })
}

fn parse_psd_levels(payload: &[u8]) -> Option<[[f32; 5]; 4]> {
    // Version (u16) + 29 enregistrements de 5 u16 ; seuls les 4 premiers
    // (maître, rouge, vert, bleu) sont mappés sur Pixelity.
    if payload.len() < 2 + 29 * 10 {
        return None;
    }
    let version = u16::from_be_bytes([payload[0], payload[1]]);
    if version != 2 {
        return None;
    }
    let mut channels = [[0.0f32, 1.0, 1.0, 0.0, 1.0]; 4];
    for (channel_index, channel) in channels.iter_mut().enumerate() {
        let base = 2 + channel_index * 10;
        let read = |index: usize| -> u16 {
            let offset = base + index * 2;
            u16::from_be_bytes([payload[offset], payload[offset + 1]])
        };
        let input_floor = read(0).min(253) as f32 / 255.0;
        let input_ceiling = read(1).clamp(2, 255) as f32 / 255.0;
        let output_floor = read(2).min(255) as f32 / 255.0;
        let output_ceiling = read(3).min(255) as f32 / 255.0;
        let gamma = (read(4) as f32 / 100.0).clamp(0.1, 4.0);
        *channel = [
            input_floor,
            input_ceiling,
            gamma,
            output_floor,
            output_ceiling,
        ];
    }
    Some(channels)
}

fn push_feature(features: &mut Vec<String>, feature: impl Into<String>) {
    let feature = feature.into();
    if !features.iter().any(|existing| existing == &feature) {
        features.push(feature);
    }
}

fn adjustment_feature(key: &[u8; 4]) -> Option<&'static str> {
    match key {
        b"curv" => Some("réglage Courbes"),
        b"levl" => Some("réglage Niveaux"),
        b"expA" => Some("réglage Exposition"),
        b"hue2" => Some("réglage Teinte/Saturation"),
        b"vibA" => Some("réglage Vibrance"),
        b"blnc" => Some("réglage Balance couleur"),
        b"mixr" => Some("réglage Mélangeur de canaux"),
        b"blwh" => Some("réglage Noir et blanc"),
        b"nvrt" => Some("réglage Inversion"),
        b"brit" | b"phfl" | b"thrs" | b"grdm" | b"clrL" | b"post" | b"selc" => Some("réglage PSD"),
        _ => None,
    }
}

fn parse_mask_meta(data: &[u8], layer_width: u32, layer_height: u32) -> IoResult<PsdLayerMask> {
    if data.len() < 18 {
        return Err(corrupt_psd("Métadonnées de masque PSD tronquées."));
    }
    let top = i32::from_be_bytes([data[0], data[1], data[2], data[3]]);
    let left = i32::from_be_bytes([data[4], data[5], data[6], data[7]]);
    let bottom = i32::from_be_bytes([data[8], data[9], data[10], data[11]]);
    let right = i32::from_be_bytes([data[12], data[13], data[14], data[15]]);
    let flags = data[17];
    let w = right.saturating_sub(left);
    let h = bottom.saturating_sub(top);
    let width = if w < 0 { 0 } else { w as u32 };
    let height = if h < 0 { 0 } else { h as u32 };
    validate_layer_size(width, height)?;
    let _ = (layer_width, layer_height);
    Ok(PsdLayerMask {
        left,
        top,
        width,
        height,
        pixels: Vec::new(),
        disabled: flags & 0x02 != 0,
        inverted: flags & 0x04 != 0,
    })
}

fn parse_layer_record(reader: &mut Reader<'_>) -> IoResult<RawLayerRecord> {
    let top = reader.read_i32()?;
    let left = reader.read_i32()?;
    let bottom = reader.read_i32()?;
    let right = reader.read_i32()?;
    let raw_width = right.saturating_sub(left);
    let raw_height = bottom.saturating_sub(top);
    if raw_width < 0 || raw_height < 0 {
        return Err(corrupt_psd("Rectangle de calque PSD inversé."));
    }
    let width = raw_width as u32;
    let height = raw_height as u32;
    validate_layer_size(width, height)?;
    let channel_count = reader.read_u16()? as usize;
    if channel_count == 0 || channel_count > 56 {
        return Err(corrupt_psd("Nombre de canaux de calque PSD invalide."));
    }
    let mut channels = Vec::with_capacity(channel_count);
    for _ in 0..channel_count {
        let id = reader.read_i16()?;
        let len = reader.read_u32()?;
        channels.push((id, len));
    }
    let signature = reader.read_exact(4)?;
    if signature != b"8BIM" {
        return Err(corrupt_psd("Signature de mode de fusion PSD invalide."));
    }
    let blend_bytes = reader.read_exact(4)?;
    let blend_key = [
        blend_bytes[0],
        blend_bytes[1],
        blend_bytes[2],
        blend_bytes[3],
    ];
    let mut features = Vec::new();
    let mut solid_fill = None;
    let mut psd_levels = None;
    let mut psd_color_balance = None;
    let mut psd_hsl = None;
    let mut psd_curves = None;
    let mut psd_vibrance = None;
    let mut psd_black_white = None;
    let mut psd_channel_mixer = None;
    let mut psd_exposure = None;
    let mut psd_gradient_fill = None;
    let mut psd_posterize = None;
    let mut psd_threshold = None;
    if &blend_key == b"diss" {
        push_feature(&mut features, "mode Dissolve");
    }
    let blend = blend_label_from_key(&blend_key);
    let opacity = reader.read_u8()? as f32 / 255.0;
    let clipping = reader.read_u8()? != 0;
    let flags = reader.read_u8()?;
    reader.read_u8()?; // filler
    let visible = flags & 0x02 == 0;
    let lock_transparency = flags & 0x01 != 0;

    let extra_len = reader.read_u32()? as usize;
    let mut extra = reader.sub_reader(extra_len)?;
    let mask_len = extra.read_u32()? as usize;
    let mask_meta = if mask_len > 0 {
        let mask_data = extra.read_exact(mask_len)?;
        let mask = parse_mask_meta(mask_data, width, height)?;
        Some((mask, None))
    } else {
        None
    };
    let blending_len = extra.read_u32()? as usize;
    extra.skip(blending_len)?;
    let mut name = read_pascal_padded4(&mut extra)?;
    let mut section_divider = None;
    while extra.remaining() >= 12 {
        let sig = extra.read_exact(4)?;
        if sig != b"8BIM" && sig != b"8B64" {
            break;
        }
        let key_bytes = extra.read_exact(4)?;
        let key = [key_bytes[0], key_bytes[1], key_bytes[2], key_bytes[3]];
        let len = extra.read_u32()? as usize;
        let padded = len + (len & 1);
        let payload = if extra.remaining() >= padded {
            let bytes = extra.read_exact(padded)?;
            &bytes[..len]
        } else {
            extra.read_exact(len)?
        };
        match &key {
            b"luni" => {
                if let Some(unicode) = read_luni(payload) {
                    if !unicode.is_empty() {
                        name = unicode;
                    }
                }
            }
            b"lsct" | b"lsdk" if payload.len() >= 4 => {
                let code = u32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]);
                section_divider = Some(PsdSectionDivider::from_code(code));
            }
            b"TySh" => push_feature(&mut features, "texte"),
            b"vmsk" | b"vsms" | b"vscg" => push_feature(&mut features, "masque vectoriel"),
            b"SoCo" => {
                push_feature(&mut features, "remplissage couleur");
                if let Some(color) = parse_solid_color_descriptor(payload) {
                    solid_fill = Some(color);
                }
            }
            b"mixr" => {
                push_feature(&mut features, "réglage Mélangeur de canaux");
                if let Some(mixer) = parse_channel_mixer(payload) {
                    psd_channel_mixer = Some(mixer);
                }
            }
            b"expA" => {
                push_feature(&mut features, "réglage Exposition");
                if let Some(exposure) = parse_exposure(payload) {
                    psd_exposure = Some(exposure);
                }
            }
            b"blwh" => {
                push_feature(&mut features, "réglage Noir et blanc");
                if let Some(bw) = parse_black_white(payload) {
                    psd_black_white = Some(bw);
                }
            }
            b"vibA" => {
                push_feature(&mut features, "réglage Vibrance");
                if let Some(vibrance) = parse_vibrance(payload) {
                    psd_vibrance = Some(vibrance);
                }
            }
            b"hue2" | b"hue " => {
                push_feature(&mut features, "réglage Teinte/Saturation");
                if let Some(hsl) = parse_hsl(payload) {
                    psd_hsl = Some(hsl);
                }
            }
            b"curv" => {
                push_feature(&mut features, "réglage Courbes");
                if let Some(curves) = parse_curves(payload) {
                    psd_curves = Some(curves);
                }
            }
            b"blnc" => {
                push_feature(&mut features, "réglage Balance couleur");
                if let Some(balance) = parse_color_balance(payload) {
                    psd_color_balance = Some(balance);
                }
            }
            b"levl" => {
                push_feature(&mut features, "réglage Niveaux");
                if let Some(levels) = parse_psd_levels(payload) {
                    psd_levels = Some(levels);
                }
            }
            b"GdFl" => {
                push_feature(&mut features, "remplissage dégradé");
                if let Some(gradient) = parse_gradient_fill_descriptor(payload) {
                    psd_gradient_fill = Some(gradient);
                }
            }
            b"post" => {
                push_feature(&mut features, "réglage Postérisation");
                if payload.len() >= 2 {
                    psd_posterize = Some(u16::from_be_bytes([payload[0], payload[1]]));
                }
            }
            b"thrs" => {
                push_feature(&mut features, "réglage Seuil");
                if payload.len() >= 2 {
                    psd_threshold = Some(u16::from_be_bytes([payload[0], payload[1]]));
                }
            }
            b"PtFl" => push_feature(&mut features, "remplissage motif"),
            b"lfx2" | b"lrFX" => push_feature(&mut features, "effets de calque"),
            b"SoLd" | b"PlLd" | b"lnk2" => push_feature(&mut features, "objet intelligent"),
            _ => {
                if let Some(feature) = adjustment_feature(&key) {
                    push_feature(&mut features, feature);
                }
            }
        }
    }
    Ok(RawLayerRecord {
        name,
        left,
        top,
        width,
        height,
        channels,
        blend,
        opacity,
        visible,
        clipping,
        lock_transparency,
        section_divider,
        mask_meta,
        features,
        solid_fill,
        psd_levels,
        psd_color_balance,
        psd_hsl,
        psd_curves,
        psd_vibrance,
        psd_black_white,
        psd_channel_mixer,
        psd_exposure,
        psd_gradient_fill,
        psd_posterize,
        psd_threshold,
    })
}

fn combine_layer_pixels(
    width: u32,
    height: u32,
    channels: &[(i16, Vec<u8>)],
    color_mode: u16,
    palette: &[u8],
) -> IoResult<Vec<u8>> {
    let pixels = width as usize * height as usize;
    let find = |id: i16| {
        channels
            .iter()
            .find(|(channel_id, _)| *channel_id == id)
            .map(|(_, data)| data.as_slice())
    };
    let used_max = if color_mode == 4 { 3 } else { 2 };
    if channels
        .iter()
        .filter(|(id, _)| *id >= -1 && *id <= used_max)
        .any(|(_, data)| data.len() != pixels)
    {
        return Err(corrupt_psd("Canal de calque PSD de taille incohérente."));
    }
    let alpha = find(-1);
    let mut out = vec![0u8; pixels * 4];
    match color_mode {
        1 => {
            let gray = find(0);
            for index in 0..pixels {
                let value = gray.map_or(0, |data| data[index]);
                let offset = index * 4;
                out[offset] = value;
                out[offset + 1] = value;
                out[offset + 2] = value;
                out[offset + 3] = alpha.map_or(255, |data| data[index]);
            }
        }
        2 => {
            if palette.len() < 768 {
                return Err(corrupt_psd("Palette PSD indexée absente ou tronquée."));
            }
            let index_channel = find(0);
            for index in 0..pixels {
                let palette_index = index_channel.map_or(0, |data| data[index]) as usize;
                let base = palette_index.min(255) * 3;
                let offset = index * 4;
                out[offset] = palette[base];
                out[offset + 1] = palette[base + 1];
                out[offset + 2] = palette[base + 2];
                out[offset + 3] = alpha.map_or(255, |data| data[index]);
            }
        }
        4 => {
            let cyan = find(0);
            let magenta = find(1);
            let yellow = find(2);
            let black = find(3);
            for index in 0..pixels {
                let c = cyan.map_or(0, |data| data[index]) as u16;
                let m = magenta.map_or(0, |data| data[index]) as u16;
                let y = yellow.map_or(0, |data| data[index]) as u16;
                let k = black.map_or(0, |data| data[index]) as u16;
                let inv_k = 255 - k;
                let offset = index * 4;
                out[offset] = (((255 - c) * inv_k) / 255) as u8;
                out[offset + 1] = (((255 - m) * inv_k) / 255) as u8;
                out[offset + 2] = (((255 - y) * inv_k) / 255) as u8;
                out[offset + 3] = alpha.map_or(255, |data| data[index]);
            }
        }
        _ => {
            let red = find(0);
            let green = find(1);
            let blue = find(2);
            for index in 0..pixels {
                let offset = index * 4;
                out[offset] = red.map_or(0, |data| data[index]);
                out[offset + 1] = green.map_or(0, |data| data[index]);
                out[offset + 2] = blue.map_or(0, |data| data[index]);
                out[offset + 3] = alpha.map_or(255, |data| data[index]);
            }
        }
    }
    Ok(out)
}

fn parse_layers(
    section: &mut Reader<'_>,
    width: u32,
    height: u32,
    bit_depth: u16,
    color_mode: u16,
    palette: &[u8],
    budget: &mut u64,
) -> IoResult<Vec<PsdLayer>> {
    if section.remaining() < 4 {
        return Ok(Vec::new());
    }
    let layer_info_len = section.read_u32()? as usize;
    if layer_info_len == 0 {
        return Ok(Vec::new());
    }
    let mut info = section.sub_reader(layer_info_len)?;
    if info.remaining() < 2 {
        return Err(corrupt_psd("Section de calques PSD tronquée."));
    }
    let raw_count = info.read_i16()?;
    let count = raw_count.unsigned_abs() as usize;
    if count > MAX_PSD_LAYERS {
        return Err(too_large_psd(format!(
            "Trop de calques PSD : {count} (max {MAX_PSD_LAYERS})."
        )));
    }
    if count == 0 {
        return Ok(Vec::new());
    }
    let mut records = Vec::with_capacity(count);
    for _ in 0..count {
        records.push(parse_layer_record(&mut info)?);
    }
    let mut decoded_channels: Vec<Vec<(i16, Vec<u8>)>> = Vec::with_capacity(count);
    for record in &records {
        let mut channels = Vec::with_capacity(record.channels.len());
        for &(id, len) in &record.channels {
            let block = info.read_exact(len as usize)?;
            let (channel_width, channel_height) = if id == -2 {
                record
                    .mask_meta
                    .as_ref()
                    .map(|(mask, _)| (mask.width, mask.height))
                    .unwrap_or((0, 0))
            } else if id == -3 {
                (0, 0)
            } else {
                (record.width, record.height)
            };
            let data = if channel_width == 0 || channel_height == 0 {
                Vec::new()
            } else {
                decode_channel_block(block, channel_width, channel_height, bit_depth, budget)?
            };
            channels.push((id, data));
        }
        decoded_channels.push(channels);
    }
    let mut layers = Vec::with_capacity(count);
    for (record, channels) in records.into_iter().zip(decoded_channels) {
        let pixels =
            combine_layer_pixels(record.width, record.height, &channels, color_mode, palette)?;
        let mut mask = record.mask_meta.map(|(mask, _)| mask);
        if let Some(mask_ref) = mask.as_mut() {
            if let Some((_, mask_pixels)) = channels.iter().find(|(id, _)| *id == -2) {
                let expected = mask_ref.width as usize * mask_ref.height as usize;
                if mask_pixels.len() == expected {
                    mask_ref.pixels = mask_pixels.clone();
                } else if expected == 0 {
                    mask_ref.pixels = Vec::new();
                } else {
                    return Err(corrupt_psd("Canal de masque PSD incohérent."));
                }
            }
            if mask_ref.width == 0 || mask_ref.height == 0 {
                // Masque vide : on l'ignore.
                mask = None;
            }
        }
        let _ = (width, height);
        layers.push(PsdLayer {
            name: record.name,
            left: record.left,
            top: record.top,
            width: record.width,
            height: record.height,
            pixels,
            visible: record.visible,
            opacity: record.opacity,
            blend: record.blend,
            clipping: record.clipping,
            lock_transparency: record.lock_transparency,
            section_divider: record.section_divider,
            mask,
            features: record.features,
            solid_fill: record.solid_fill,
            psd_levels: record.psd_levels,
            psd_color_balance: record.psd_color_balance,
            psd_hsl: record.psd_hsl,
            psd_curves: record.psd_curves,
            psd_vibrance: record.psd_vibrance,
            psd_black_white: record.psd_black_white,
            psd_channel_mixer: record.psd_channel_mixer,
            psd_exposure: record.psd_exposure,
            psd_gradient_fill: record.psd_gradient_fill,
            psd_posterize: record.psd_posterize,
            psd_threshold: record.psd_threshold,
        });
    }
    Ok(layers)
}

fn parse_composite(
    reader: &mut Reader<'_>,
    header: &PsdHeaderInfo,
    palette: &[u8],
    budget: &mut u64,
) -> IoResult<Vec<u8>> {
    if reader.remaining() < 2 {
        return Err(IoError::new(
            "psd_missing_composite",
            "Image fusionnée absente du PSD.",
        ));
    }
    let width = header.width;
    let height = header.height;
    let channels = header.channels as usize;
    let bps = depth_bytes(header.bit_depth)?;
    let minimum = match header.color_mode {
        1 | 2 => 1,
        3 => 3,
        4 => 4,
        _ => 3,
    };
    if channels < minimum {
        return Err(corrupt_psd(format!(
            "Image PSD avec {channels} canal/canaux, minimum {minimum} attendu pour ce mode."
        )));
    }
    let pixels = width as usize * height as usize;
    let expected_bytes = pixels
        .checked_mul(channels)
        .and_then(|count| count.checked_mul(bps))
        .ok_or_else(|| too_large_psd("Image fusionnée PSD trop grande."))?;
    consume_budget(budget, expected_bytes as u64)?;
    let compression = reader.read_u16()?;
    let mut planes: Vec<Vec<u8>> = Vec::with_capacity(channels);
    match compression {
        0 => {
            let raw = reader.read_exact(expected_bytes)?;
            let plane_bytes = pixels * bps;
            for channel in 0..channels {
                let start = channel * plane_bytes;
                planes.push(channel_to_8bit(
                    raw[start..start + plane_bytes].to_vec(),
                    bps,
                ));
            }
        }
        1 => {
            let count = height as usize * channels;
            let counts_len = count
                .checked_mul(2)
                .ok_or_else(|| too_large_psd("Table RLE PSD débordante."))?;
            let counts_bytes = reader.read_exact(counts_len)?;
            let counts: Vec<u16> = counts_bytes
                .chunks_exact(2)
                .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
                .collect();
            let total: usize = counts.iter().map(|count| *count as usize).sum();
            let data = reader.read_exact(total)?;
            let mut pos = 0usize;
            for channel in 0..channels {
                let channel_counts =
                    &counts[channel * height as usize..(channel + 1) * height as usize];
                let mut plane = Vec::with_capacity(pixels * bps);
                let row_bytes = width as usize * bps;
                for &row_count in channel_counts {
                    let len = row_count as usize;
                    let end = pos
                        .checked_add(len)
                        .filter(|end| *end <= data.len())
                        .ok_or_else(|| corrupt_psd("Données RLE fusionnées tronquées."))?;
                    let row = decode_row(&data[pos..end], row_bytes)?;
                    plane.extend_from_slice(&row);
                    pos = end;
                }
                planes.push(channel_to_8bit(plane, bps));
            }
            if pos != data.len() {
                return Err(corrupt_psd("Données RLE fusionnées incohérentes."));
            }
        }
        2 | 3 => {
            let raw = reader.read_exact(reader.remaining())?;
            let mut inflated = inflate(raw, expected_bytes, "fusionné")?;
            let plane_bytes = pixels * bps;
            if compression == 3 {
                for channel in 0..channels {
                    let start = channel * plane_bytes;
                    undo_prediction(
                        &mut inflated[start..start + plane_bytes],
                        width,
                        height,
                        bps,
                    );
                }
            }
            for channel in 0..channels {
                let start = channel * plane_bytes;
                planes.push(channel_to_8bit(
                    inflated[start..start + plane_bytes].to_vec(),
                    bps,
                ));
            }
        }
        other => {
            return Err(unsupported_psd(format!(
                "Compression d'image fusionnée PSD inconnue : {other}."
            )));
        }
    }
    let mut out = vec![0u8; pixels * 4];
    let alpha = match header.color_mode {
        1 | 2 => planes.get(1),
        3 => planes.get(3),
        4 => planes.get(4),
        _ => None,
    };
    match header.color_mode {
        1 => {
            for index in 0..pixels {
                let value = planes[0][index];
                let offset = index * 4;
                out[offset] = value;
                out[offset + 1] = value;
                out[offset + 2] = value;
                out[offset + 3] = alpha.map_or(255, |plane| plane[index]);
            }
        }
        2 => {
            if palette.len() < 768 {
                return Err(corrupt_psd("Palette PSD indexée absente ou tronquée."));
            }
            for index in 0..pixels {
                let palette_index = planes[0][index] as usize;
                let base = palette_index.min(255) * 3;
                let offset = index * 4;
                out[offset] = palette[base];
                out[offset + 1] = palette[base + 1];
                out[offset + 2] = palette[base + 2];
                out[offset + 3] = alpha.map_or(255, |plane| plane[index]);
            }
        }
        4 => {
            for index in 0..pixels {
                let c = planes[0][index] as u16;
                let m = planes[1][index] as u16;
                let y = planes[2][index] as u16;
                let k = planes[3][index] as u16;
                let inv_k = 255 - k;
                let offset = index * 4;
                out[offset] = (((255 - c) * inv_k) / 255) as u8;
                out[offset + 1] = (((255 - m) * inv_k) / 255) as u8;
                out[offset + 2] = (((255 - y) * inv_k) / 255) as u8;
                out[offset + 3] = alpha.map_or(255, |plane| plane[index]);
            }
        }
        _ => {
            let alpha = planes.get(3).map(Vec::as_slice);
            for index in 0..pixels {
                let offset = index * 4;
                out[offset] = planes[0][index];
                out[offset + 1] = planes[1][index];
                out[offset + 2] = planes[2][index];
                out[offset + 3] = alpha.map_or(255, |plane| plane[index]);
            }
        }
    }
    Ok(out)
}

pub(crate) struct PsdHeaderInfo {
    pub(crate) channels: u16,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) bit_depth: u16,
    pub(crate) color_mode: u16,
}

/// Lit et décode un fichier PSD v1 (RVB, niveaux de gris, indexé, CMJN) en
/// 8 ou 16 bits.
pub fn read_psd(bytes: &[u8]) -> IoResult<PsdFile> {
    let mut reader = Reader::new(bytes);
    if reader.remaining() < 26 {
        return Err(invalid_psd("Fichier PSD trop court pour son en-tête."));
    }
    let signature = reader.read_exact(4)?;
    if signature != PSD_SIGNATURE {
        return Err(invalid_psd("Signature PSD 8BPS absente."));
    }
    let version = reader.read_u16()?;
    if version != 1 {
        return Err(unsupported_psd(format!(
            "Version PSD {version} non prise en charge (PSD v1 attendu)."
        )));
    }
    reader.skip(6)?;
    let channels = reader.read_u16()?;
    if channels == 0 || channels > 56 {
        return Err(corrupt_psd("Nombre de canaux PSD invalide."));
    }
    let height = reader.read_u32()?;
    let width = reader.read_u32()?;
    validate_dimensions(width, height, 0)?;
    let bit_depth = reader.read_u16()?;
    let color_mode = reader.read_u16()?;
    if !matches!(bit_depth, 8 | 16) {
        return Err(unsupported_psd(format!(
            "Profondeur PSD {bit_depth} bits non prise en charge (8 ou 16 bits attendus)."
        )));
    }
    if !matches!(color_mode, 1..=4) {
        return Err(unsupported_psd(format!(
            "Mode couleur PSD {color_mode} non pris en charge (RVB, niveaux de gris, indexé ou CMJN attendus)."
        )));
    }

    let color_mode_len = reader.read_u32()? as usize;
    let color_mode_data = reader.read_exact(color_mode_len)?;
    let palette: &[u8] = if color_mode == 2 {
        color_mode_data
    } else {
        &[]
    };
    if color_mode == 2 && palette.len() < 768 {
        return Err(corrupt_psd("Palette PSD indexée absente ou tronquée."));
    }

    let (resources, icc_profile, resolution) = parse_resources(&mut reader)?;

    let mut budget = MAX_PSD_DECOMPRESSED_BYTES;
    let layer_mask_len = reader.read_u32()? as usize;
    let mut layers = Vec::new();
    if layer_mask_len > 0 {
        let mut section = reader.sub_reader(layer_mask_len)?;
        layers = parse_layers(
            &mut section,
            width,
            height,
            bit_depth,
            color_mode,
            palette,
            &mut budget,
        )?;
    }
    let composite = parse_composite(
        &mut reader,
        &PsdHeaderInfo {
            channels,
            width,
            height,
            bit_depth,
            color_mode,
        },
        palette,
        &mut budget,
    )?;

    Ok(PsdFile {
        version,
        channels,
        color_mode,
        bit_depth,
        width,
        height,
        layers,
        composite,
        icc_profile,
        resolution,
        resources,
    })
}
