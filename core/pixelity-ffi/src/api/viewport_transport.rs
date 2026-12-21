//! Transport des frames viewport : clés, dirty-rects et prémultiplication.

use pixelity_core::Rect;

use super::dto::{RectDto, ViewportRequestDto};

/// Prémultiplie en place des pixels RGBA8 sRGB droits.
///
/// Même formule entière que `premultiplyRgba` côté Dart
/// (`(canal * alpha + 127) / 255`) pour un rendu identique, mais sans
/// allocation et avec un chemin rapide pour les pixels opaques.
pub(super) fn premultiply_rgba_in_place(pixels: &mut [u8]) {
    for pixel in pixels.chunks_exact_mut(4) {
        let alpha = pixel[3];
        if alpha == 255 {
            continue;
        }
        if alpha == 0 {
            pixel[0] = 0;
            pixel[1] = 0;
            pixel[2] = 0;
            continue;
        }
        let a = alpha as u32;
        for channel in &mut pixel[..3] {
            *channel = ((*channel as u32 * a + 127) / 255) as u8;
        }
    }
}

/// Boîte englobante des dirty-rects du renderer, en pixels de sortie.
pub(super) fn dirty_bounds(dirty: &[RectDto], width: u32, height: u32) -> Option<Rect> {
    let full = Rect::from_size(width, height);
    let mut bounds = Rect::empty();
    for rect in dirty {
        let clipped = Rect::new(rect.x, rect.y, rect.width, rect.height).intersection(&full);
        if !clipped.is_empty() {
            bounds = bounds.union(&clipped);
        }
    }
    (!bounds.is_empty()).then_some(bounds)
}

/// Extrait en place la sous-région RGBA d'une frame complète.
///
/// Chaque ligne destination est au début du même tampon, à une position
/// toujours inférieure ou égale à sa source (`region_x, region_y >= 0` et
/// `region_w <= frame_width`) : `copy_within` décale les lignes vers le haut
/// sans allocation ni tampon temporaire. Retourne le nombre d'octets conservés.
pub(super) fn crop_pixels_to_region_in_place(
    pixels: &mut Vec<u8>,
    frame_width: usize,
    frame_height: usize,
    region: Rect,
) -> Option<usize> {
    if region.is_empty() || region.x < 0 || region.y < 0 {
        return None;
    }
    let region_x = region.x as usize;
    let region_y = region.y as usize;
    let region_w = region.width as usize;
    let region_h = region.height as usize;
    if region_x + region_w > frame_width || region_y + region_h > frame_height {
        return None;
    }
    let row_bytes = frame_width.checked_mul(4)?;
    if pixels.len() != row_bytes.checked_mul(frame_height)? {
        return None;
    }
    let region_row_bytes = region_w.checked_mul(4)?;
    let cropped_len = region_row_bytes.checked_mul(region_h)?;
    if pixels.len() < cropped_len {
        return None;
    }
    for row in 0..region_h {
        let start = (region_y + row) * row_bytes + region_x * 4;
        let end = start + region_row_bytes;
        let destination = row * region_row_bytes;
        if destination != start {
            pixels.copy_within(start..end, destination);
        }
    }
    pixels.truncate(cropped_len);
    Some(cropped_len)
}

/// Clé d'identification bit à bit d'une requête de viewport.
pub(super) fn viewport_key(request: &ViewportRequestDto) -> [u64; 6] {
    [
        request.x.to_bits(),
        request.y.to_bits(),
        request.width.to_bits(),
        request.height.to_bits(),
        request.out_width as u64,
        request.out_height as u64,
    ]
}
