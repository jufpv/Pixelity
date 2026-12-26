//! Encodage/décodage PackBits (RLE PSD) par ligne.

use super::corrupt_psd;
use crate::IoResult;

/// Encode une ligne avec l'algorithme PackBits (paires répétées et littéraux).
pub(crate) fn encode_row(row: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < row.len() {
        let mut run = 1usize;
        while i + run < row.len() && row[i + run] == row[i] && run < 128 {
            run += 1;
        }
        if run >= 3 {
            out.push((257 - run) as u8);
            out.push(row[i]);
            i += run;
            continue;
        }
        let start = i;
        let mut literal = 0usize;
        while i < row.len() && literal < 128 {
            if i + 2 < row.len() && row[i] == row[i + 1] && row[i] == row[i + 2] {
                break;
            }
            i += 1;
            literal += 1;
        }
        // Sécurité : une paire finalement isolée est toujours relue en littéral.
        if literal == 0 {
            literal = 1;
            i += 1;
        }
        out.push((literal - 1) as u8);
        out.extend_from_slice(&row[start..start + literal]);
    }
    out
}

/// Décode une ligne PackBits et vérifie qu'elle produit exactement `expected`
/// octets sans dépasser le tampon source.
pub(crate) fn decode_row(src: &[u8], expected: usize) -> IoResult<Vec<u8>> {
    let mut out = Vec::with_capacity(expected);
    let mut pos = 0usize;
    while out.len() < expected {
        if pos >= src.len() {
            return Err(corrupt_psd("Ligne RLE tronquée."));
        }
        let header = src[pos] as i8;
        pos += 1;
        if header >= 0 {
            let count = header as usize + 1;
            let end = pos
                .checked_add(count)
                .filter(|end| *end <= src.len())
                .ok_or_else(|| corrupt_psd("Littéral RLE tronqué."))?;
            if out.len() + count > expected {
                return Err(corrupt_psd("Ligne RLE plus longue que la largeur."));
            }
            out.extend_from_slice(&src[pos..end]);
            pos = end;
        } else if header != -128 {
            let count = (1 - header as i32) as usize;
            if pos >= src.len() {
                return Err(corrupt_psd("Répétition RLE tronquée."));
            }
            if out.len() + count > expected {
                return Err(corrupt_psd("Ligne RLE plus longue que la largeur."));
            }
            let value = src[pos];
            pos += 1;
            out.resize(out.len() + count, value);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packbits_aller_retour() {
        let rows: Vec<Vec<u8>> = vec![
            vec![],
            vec![7],
            vec![7, 7],
            vec![7, 7, 7],
            vec![1, 2, 3, 4, 5],
            vec![9; 300],
            (0..=255u8).collect(),
            vec![1, 1, 2, 2, 2, 3, 4, 4, 4, 4, 5],
        ];
        for row in rows {
            let encoded = encode_row(&row);
            let decoded = decode_row(&encoded, row.len()).unwrap();
            assert_eq!(decoded, row);
        }
    }

    #[test]
    fn packbits_ligne_tronquee_ou_trop_longue() {
        assert_eq!(decode_row(&[3], 4).unwrap_err().code, "psd_corrupt");
        assert_eq!(decode_row(&[1, 1, 2], 1).unwrap_err().code, "psd_corrupt");
        assert_eq!(
            decode_row(&[255, 1, 2, 3], 1).unwrap_err().code,
            "psd_corrupt"
        );
    }
}
