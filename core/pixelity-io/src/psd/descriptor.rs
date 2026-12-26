//! Lecture minimale et sûre des descripteurs PSD (`ActionDescriptor`) pour
//! extraire les réglages de remplissage couleur (`SoCo`) et dégradé (`GdFl`).

use super::{
    PsdGradientColorStop, PsdGradientFillData, PsdGradientInterpolation, PsdGradientKind,
    PsdGradientOpacityStop,
};

const MAX_DEPTH: usize = 16;
const MAX_GRADIENT_STOPS: usize = 64;

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    fn read_exact(&mut self, len: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(len)?;
        if end > self.data.len() {
            return None;
        }
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Some(slice)
    }

    fn skip(&mut self, len: usize) -> Option<()> {
        self.read_exact(len).map(|_| ())
    }

    fn read_u32(&mut self) -> Option<u32> {
        let bytes = self.read_exact(4)?;
        Some(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn read_i32(&mut self) -> Option<i32> {
        let bytes = self.read_exact(4)?;
        Some(i32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn read_i64(&mut self) -> Option<i64> {
        let bytes = self.read_exact(8)?;
        Some(i64::from_be_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ]))
    }

    fn read_f64(&mut self) -> Option<f64> {
        let bytes = self.read_exact(8)?;
        let value = f64::from_be_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ]);
        value.is_finite().then_some(value)
    }

    fn read_unit_float(&mut self) -> Option<f64> {
        let _unit = self.read_exact(4)?;
        self.read_f64()
    }

    fn read_enum_key(&mut self) -> Option<[u8; 4]> {
        let _type_id = self.read_key()?;
        let value = self.read_key()?;
        if value.len() != 4 {
            return None;
        }
        Some([value[0], value[1], value[2], value[3]])
    }

    fn read_count(&mut self, max: usize) -> Option<usize> {
        let count = self.read_u32()? as usize;
        if count > max || count > self.remaining() / 4 {
            return None;
        }
        Some(count)
    }

    fn read_optional_number(&mut self, ostype: &[u8; 4]) -> Option<Option<f64>> {
        let value = match ostype {
            b"doub" => Some(self.read_f64()?),
            b"UntF" => Some(self.read_unit_float()?),
            b"long" => Some(self.read_i32()? as f64),
            b"comp" => Some(self.read_i64()? as f64),
            _ => None,
        };
        Some(value)
    }

    fn skip_unicode_string(&mut self) -> Option<()> {
        let count = self.read_u32()? as usize;
        let bytes = count.checked_mul(2)?;
        if bytes > self.remaining() {
            return None;
        }
        self.skip(bytes)
    }

    /// Lit une clé PSD (longueur 0 = clé compacte de 4 octets).
    fn read_key(&mut self) -> Option<Vec<u8>> {
        let length = self.read_u32()? as usize;
        let bytes = if length == 0 { 4 } else { length };
        if bytes > 64 || bytes > self.remaining() {
            return None;
        }
        self.read_exact(bytes).map(|slice| slice.to_vec())
    }

    fn skip_length_block(&mut self) -> Option<()> {
        let length = self.read_u32()? as usize;
        if length > self.remaining() {
            return None;
        }
        self.skip(length)
    }

    fn skip_descriptor_body(&mut self, depth: usize) -> Option<()> {
        if depth > MAX_DEPTH {
            return None;
        }
        self.skip_unicode_string()?;
        self.read_key()?;
        let count = self.read_u32()? as usize;
        if count > 4096 || count > self.remaining() / 4 {
            return None;
        }
        for _ in 0..count {
            self.read_key()?;
            let ostype = self.read_exact(4)?;
            let key = [ostype[0], ostype[1], ostype[2], ostype[3]];
            self.skip_value(&key, depth + 1)?;
        }
        Some(())
    }

    fn skip_value(&mut self, ostype: &[u8; 4], depth: usize) -> Option<()> {
        if depth > MAX_DEPTH {
            return None;
        }
        match ostype {
            b"Objc" | b"GlbO" => self.skip_descriptor_body(depth + 1),
            b"VlLs" => {
                let count = self.read_u32()? as usize;
                if count > 4096 || count > self.remaining() / 4 {
                    return None;
                }
                for _ in 0..count {
                    let ostype = self.read_exact(4)?;
                    let key = [ostype[0], ostype[1], ostype[2], ostype[3]];
                    self.skip_value(&key, depth + 1)?;
                }
                Some(())
            }
            b"doub" => self.skip(8),
            b"UntF" => self.skip(12),
            b"UnFl" => {
                self.skip(4)?;
                let count = self.read_u32()? as usize;
                let bytes = count.checked_mul(8)?;
                if bytes > self.remaining() {
                    return None;
                }
                self.skip(bytes)
            }
            b"TEXT" => self.skip_unicode_string(),
            b"enum" => {
                self.read_key()?;
                self.read_key()?;
                Some(())
            }
            b"Enmr" => {
                self.skip_unicode_string()?;
                self.read_key()?;
                self.read_key()?;
                self.read_key()?;
                Some(())
            }
            b"long" | b"comp" | b"bool" => {
                let len = match ostype {
                    b"long" => 4,
                    b"comp" => 8,
                    _ => 1,
                };
                self.skip(len)
            }
            b"tdta" | b"alis" | b"Pth " => self.skip_length_block(),
            b"GlbC" | b"type" => {
                self.skip_unicode_string()?;
                self.read_key()?;
                Some(())
            }
            b"Name" => {
                self.skip_unicode_string()?;
                self.read_key()?;
                self.skip_unicode_string()?;
                Some(())
            }
            _ => None,
        }
    }
}

fn double_to_u8(value: f64, scale: f64) -> u8 {
    (value * scale).round().clamp(0.0, 255.0) as u8
}

/// Extrait une couleur d'un descripteur de couleur (`RGBC`, `GryC`, `CMYC`).
fn parse_color_descriptor(cursor: &mut Cursor<'_>, depth: usize) -> Option<[u8; 4]> {
    if depth > MAX_DEPTH {
        return None;
    }
    cursor.skip_unicode_string()?;
    let class_id = cursor.read_key()?;
    let count = cursor.read_u32()? as usize;
    if count > 256 || count > cursor.remaining() / 4 {
        return None;
    }
    let rgb_class = class_id.as_slice() == b"RGBC";
    let gray_class = class_id.as_slice() == b"GryC";
    let cmyk_class = class_id.as_slice() == b"CMYC";
    if !rgb_class && !gray_class && !cmyk_class {
        return None;
    }
    let mut red = 0.0f64;
    let mut green = 0.0f64;
    let mut blue = 0.0f64;
    let mut gray = 0.0f64;
    let mut cyan = 0.0f64;
    let mut magenta = 0.0f64;
    let mut yellow = 0.0f64;
    let mut black = 0.0f64;
    for _ in 0..count {
        let key = cursor.read_key()?;
        let ostype = cursor.read_exact(4)?;
        let ostype = [ostype[0], ostype[1], ostype[2], ostype[3]];
        let could_be_double = rgb_class && matches!(key.as_slice(), b"Rd  " | b"Grn " | b"Bl  ")
            || gray_class && key.as_slice() == b"Gry "
            || cmyk_class && matches!(key.as_slice(), b"Cyn " | b"Mgnt " | b"Ylw " | b"Blck");
        if could_be_double && &ostype == b"doub" {
            let value = cursor.read_f64()?;
            match key.as_slice() {
                b"Rd  " => red = value,
                b"Grn " => green = value,
                b"Bl  " => blue = value,
                b"Gry " => gray = value,
                b"Cyn " => cyan = value,
                b"Mgnt " => magenta = value,
                b"Ylw " => yellow = value,
                b"Blck" => black = value,
                _ => {}
            }
        } else {
            cursor.skip_value(&ostype, depth + 1)?;
        }
    }
    if rgb_class {
        Some([
            double_to_u8(red, 1.0),
            double_to_u8(green, 1.0),
            double_to_u8(blue, 1.0),
            255,
        ])
    } else if gray_class {
        let value = double_to_u8(gray, 1.0);
        Some([value, value, value, 255])
    } else {
        let c = (cyan / 100.0).clamp(0.0, 1.0);
        let m = (magenta / 100.0).clamp(0.0, 1.0);
        let y = (yellow / 100.0).clamp(0.0, 1.0);
        let k = (black / 100.0).clamp(0.0, 1.0);
        Some([
            ((1.0 - c) * (1.0 - k) * 255.0).round() as u8,
            ((1.0 - m) * (1.0 - k) * 255.0).round() as u8,
            ((1.0 - y) * (1.0 - k) * 255.0).round() as u8,
            255,
        ])
    }
}

/// Analyse un bloc additionnel `SoCo` et retourne la couleur unie RGB(A).
pub(crate) fn parse_solid_color_descriptor(payload: &[u8]) -> Option<[u8; 4]> {
    let mut cursor = Cursor::new(payload);
    let version = cursor.read_u32()?;
    if version != 16 {
        return None;
    }
    cursor.skip_unicode_string()?;
    let class_id = cursor.read_key()?;
    if class_id.as_slice() != b"SoCo" {
        return None;
    }
    let count = cursor.read_u32()? as usize;
    if count > 256 || count > cursor.remaining() / 4 {
        return None;
    }
    for _ in 0..count {
        let key = cursor.read_key()?;
        let ostype = cursor.read_exact(4)?;
        let ostype = [ostype[0], ostype[1], ostype[2], ostype[3]];
        if key.as_slice() == b"Clr " && &ostype == b"Objc" {
            return parse_color_descriptor(&mut cursor, 0);
        }
        cursor.skip_value(&ostype, 0)?;
    }
    None
}

pub(crate) fn parse_descriptor_scalars(payload: &[u8]) -> Option<Vec<(Vec<u8>, f64)>> {
    let mut cursor = Cursor::new(payload);
    let version = cursor.read_u32()?;
    if version != 16 {
        return None;
    }
    cursor.skip_unicode_string()?;
    let _class_id = cursor.read_key()?;
    let count = cursor.read_u32()? as usize;
    if count > 4096 || count > cursor.remaining() / 4 {
        return None;
    }
    let mut values = Vec::with_capacity(count);
    for _ in 0..count {
        let key = cursor.read_key()?;
        let ostype = cursor.read_exact(4)?;
        let ostype = [ostype[0], ostype[1], ostype[2], ostype[3]];
        let scalar = match &ostype {
            b"long" => Some(cursor.read_i32()? as f64),
            b"comp" => Some(cursor.read_i64()? as f64),
            b"doub" => cursor.read_f64(),
            b"bool" => Some((cursor.read_exact(1)?[0] != 0) as i32 as f64),
            _ => {
                cursor.skip_value(&ostype, 0)?;
                None
            }
        };
        if let Some(value) = scalar {
            values.push((key, value));
        }
    }
    Some(values)
}

fn parse_gradient_color_stop(
    cursor: &mut Cursor<'_>,
    depth: usize,
) -> Option<PsdGradientColorStop> {
    if depth > MAX_DEPTH {
        return None;
    }
    cursor.skip_unicode_string()?;
    let _class_id = cursor.read_key()?;
    let count = cursor.read_count(256)?;
    let mut location = 0.0f32;
    let mut color = None;
    let mut midpoint = 0.5f32;
    let mut user_stop = true;
    for _ in 0..count {
        let key = cursor.read_key()?;
        let ostype = cursor.read_exact(4)?;
        let ostype = [ostype[0], ostype[1], ostype[2], ostype[3]];
        match (key.as_slice(), &ostype) {
            (b"Clr ", b"Objc") => {
                color = Some(parse_color_descriptor(cursor, depth + 1)?);
            }
            (b"Type", b"enum") => {
                let kind = cursor.read_enum_key()?;
                user_stop = kind == *b"UsrS";
            }
            (b"Lctn", b"long") => {
                location = (cursor.read_i32()? as f32 / 4096.0).clamp(0.0, 1.0);
            }
            (b"Mdpn", b"long") => {
                midpoint = (cursor.read_i32()? as f32 / 100.0).clamp(0.0, 1.0);
            }
            _ => cursor.skip_value(&ostype, depth + 1)?,
        }
    }
    if user_stop && color.is_none() {
        return None;
    }
    Some(PsdGradientColorStop {
        location,
        color: color.unwrap_or([0, 0, 0, 255]),
        midpoint,
        user_stop,
    })
}

fn parse_gradient_opacity_stop(
    cursor: &mut Cursor<'_>,
    depth: usize,
) -> Option<PsdGradientOpacityStop> {
    if depth > MAX_DEPTH {
        return None;
    }
    cursor.skip_unicode_string()?;
    let _class_id = cursor.read_key()?;
    let count = cursor.read_count(256)?;
    let mut location = 0.0f32;
    let mut opacity = 1.0f32;
    let mut midpoint = 0.5f32;
    for _ in 0..count {
        let key = cursor.read_key()?;
        let ostype = cursor.read_exact(4)?;
        let ostype = [ostype[0], ostype[1], ostype[2], ostype[3]];
        match key.as_slice() {
            b"Lctn" if &ostype == b"long" => {
                location = (cursor.read_i32()? as f32 / 4096.0).clamp(0.0, 1.0);
            }
            b"Mdpn" if &ostype == b"long" => {
                midpoint = (cursor.read_i32()? as f32 / 100.0).clamp(0.0, 1.0);
            }
            b"Opct" => {
                let value = cursor.read_optional_number(&ostype)?.unwrap_or(100.0);
                opacity = (value as f32 / 100.0).clamp(0.0, 1.0);
            }
            _ => cursor.skip_value(&ostype, depth + 1)?,
        }
    }
    Some(PsdGradientOpacityStop {
        location,
        opacity,
        midpoint,
    })
}

fn parse_gradient_stop_list<T>(
    cursor: &mut Cursor<'_>,
    depth: usize,
    parse: fn(&mut Cursor<'_>, usize) -> Option<T>,
) -> Option<Vec<T>> {
    if depth > MAX_DEPTH {
        return None;
    }
    let count = cursor.read_count(MAX_GRADIENT_STOPS)?;
    let mut stops = Vec::with_capacity(count);
    for _ in 0..count {
        let ostype = cursor.read_exact(4)?;
        if ostype != b"Objc" {
            return None;
        }
        stops.push(parse(cursor, depth + 1)?);
    }
    Some(stops)
}

struct ParsedGradient {
    custom_stops: bool,
    smoothness: f32,
    color_stops: Vec<PsdGradientColorStop>,
    opacity_stops: Vec<PsdGradientOpacityStop>,
}

fn parse_gradient_descriptor(cursor: &mut Cursor<'_>, depth: usize) -> Option<ParsedGradient> {
    if depth > MAX_DEPTH {
        return None;
    }
    cursor.skip_unicode_string()?;
    let _class_id = cursor.read_key()?;
    let count = cursor.read_count(4096)?;
    let mut parsed = ParsedGradient {
        custom_stops: false,
        smoothness: 1.0,
        color_stops: Vec::new(),
        opacity_stops: Vec::new(),
    };
    for _ in 0..count {
        let key = cursor.read_key()?;
        let ostype = cursor.read_exact(4)?;
        let ostype = [ostype[0], ostype[1], ostype[2], ostype[3]];
        match (key.as_slice(), &ostype) {
            (b"GrdF", b"enum") => {
                let form = cursor.read_enum_key()?;
                parsed.custom_stops = form == *b"CstS";
            }
            (b"Intr", _) => {
                if let Some(value) = cursor.read_optional_number(&ostype)? {
                    parsed.smoothness = (value / 4096.0).clamp(0.0, 1.0) as f32;
                }
            }
            (b"Clrs", b"VlLs") => {
                parsed.color_stops =
                    parse_gradient_stop_list(cursor, depth + 1, parse_gradient_color_stop)?;
            }
            (b"Trns", b"VlLs") => {
                parsed.opacity_stops =
                    parse_gradient_stop_list(cursor, depth + 1, parse_gradient_opacity_stop)?;
            }
            _ => cursor.skip_value(&ostype, depth + 1)?,
        }
    }
    Some(parsed)
}

fn parse_gradient_offset(cursor: &mut Cursor<'_>, depth: usize) -> Option<(f32, f32)> {
    if depth > MAX_DEPTH {
        return None;
    }
    cursor.skip_unicode_string()?;
    let _class_id = cursor.read_key()?;
    let count = cursor.read_count(256)?;
    let mut x = 0.0f32;
    let mut y = 0.0f32;
    for _ in 0..count {
        let key = cursor.read_key()?;
        let ostype = cursor.read_exact(4)?;
        let ostype = [ostype[0], ostype[1], ostype[2], ostype[3]];
        match key.as_slice() {
            b"Hrzn" => {
                if let Some(value) = cursor.read_optional_number(&ostype)? {
                    x = (value as f32 / 100.0).clamp(-10.0, 10.0);
                }
            }
            b"Vrtc" => {
                if let Some(value) = cursor.read_optional_number(&ostype)? {
                    y = (value as f32 / 100.0).clamp(-10.0, 10.0);
                }
            }
            _ => cursor.skip_value(&ostype, depth + 1)?,
        }
    }
    Some((x, y))
}

fn gradient_kind_from_key(key: [u8; 4]) -> PsdGradientKind {
    match &key {
        b"Lnr " => PsdGradientKind::Linear,
        b"Rdl " => PsdGradientKind::Radial,
        b"Angl" => PsdGradientKind::Angle,
        b"Rflc" => PsdGradientKind::Reflected,
        b"Dmnd" => PsdGradientKind::Diamond,
        _ => PsdGradientKind::Unknown,
    }
}

fn gradient_interpolation_from_key(key: [u8; 4]) -> PsdGradientInterpolation {
    match &key {
        b"Gcls" => PsdGradientInterpolation::Classic,
        b"Perc" => PsdGradientInterpolation::Perceptual,
        b"Lnr " => PsdGradientInterpolation::Linear,
        b"Smoo" => PsdGradientInterpolation::Smooth,
        _ => PsdGradientInterpolation::Unknown,
    }
}

/// Analyse un bloc additionnel `GdFl` et retourne les paramètres du dégradé.
pub(crate) fn parse_gradient_fill_descriptor(payload: &[u8]) -> Option<PsdGradientFillData> {
    let mut cursor = Cursor::new(payload);
    let version = cursor.read_u32()?;
    if version != 16 {
        return None;
    }
    cursor.skip_unicode_string()?;
    let _class_id = cursor.read_key()?;
    let count = cursor.read_count(4096)?;
    let mut kind = PsdGradientKind::Unknown;
    let mut angle = 0.0f32;
    let mut scale = 1.0f32;
    let mut reverse = false;
    let mut offset_x = 0.0f32;
    let mut offset_y = 0.0f32;
    let mut interpolation = PsdGradientInterpolation::Classic;
    let mut gradient: Option<ParsedGradient> = None;
    for _ in 0..count {
        let key = cursor.read_key()?;
        let ostype = cursor.read_exact(4)?;
        let ostype = [ostype[0], ostype[1], ostype[2], ostype[3]];
        match (key.as_slice(), &ostype) {
            (b"Grad", b"Objc") => {
                gradient = Some(parse_gradient_descriptor(&mut cursor, 1)?);
            }
            (b"Type", b"enum") => {
                kind = gradient_kind_from_key(cursor.read_enum_key()?);
            }
            (b"Angl", _) => {
                let value = cursor.read_optional_number(&ostype)?.unwrap_or(0.0);
                angle = value as f32;
                if !angle.is_finite() {
                    return None;
                }
            }
            (b"Scl ", _) => {
                let value = cursor.read_optional_number(&ostype)?.unwrap_or(100.0);
                scale = (value as f32 / 100.0).clamp(0.0, 100.0);
            }
            (b"Rvrs", b"bool") => {
                reverse = cursor.read_exact(1)?[0] != 0;
            }
            (b"Ofst", b"Objc") => {
                let (x, y) = parse_gradient_offset(&mut cursor, 1)?;
                offset_x = x;
                offset_y = y;
            }
            (b"gradientsInterpolationMethod", b"enum") => {
                interpolation = gradient_interpolation_from_key(cursor.read_enum_key()?);
            }
            _ => cursor.skip_value(&ostype, 1)?,
        }
    }
    let gradient = gradient?;
    Some(PsdGradientFillData {
        kind,
        angle,
        scale,
        reverse,
        offset_x,
        offset_y,
        interpolation,
        smoothness: gradient.smoothness,
        custom_stops: gradient.custom_stops,
        color_stops: gradient.color_stops,
        opacity_stops: gradient.opacity_stops,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descripteur_vide_ou_tronque_renvoie_none() {
        assert!(parse_solid_color_descriptor(&[]).is_none());
        assert!(parse_solid_color_descriptor(&[0u8; 8]).is_none());
        assert!(parse_solid_color_descriptor(&[0xFF; 256]).is_none());
        assert!(parse_gradient_fill_descriptor(&[]).is_none());
        assert!(parse_gradient_fill_descriptor(&[0u8; 8]).is_none());
        assert!(parse_gradient_fill_descriptor(&[0xFF; 256]).is_none());
    }
}
