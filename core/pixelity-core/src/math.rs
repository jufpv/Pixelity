//! Utilitaires numériques partagés par les moteurs de rendu et de retouche.

/// Borne des coordonnées manipulées (évite tout débordement entier).
pub const COORD_LIMIT: f32 = 1.0e7;

/// Rampe cubique douce entre `edge0` et `edge1`.
///
/// Retourne `0` avant `edge0`, `1` après `edge1`, et une interpolation
/// cubique de Hermite entre les deux. Si `edge1 <= edge0`, la fonction se
/// comporte comme un seuil en `edge1`.
pub fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    if edge1 <= edge0 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Rampe cubique douce pour une valeur déjà normalisée dans `[0, 1]`.
pub fn smoothstep01(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Borne une coordonnée flottante avant conversion entière.
pub fn clamp_coord(value: f32) -> i32 {
    if value.is_nan() {
        return 0;
    }
    value.clamp(-COORD_LIMIT, COORD_LIMIT) as i32
}

/// Borne une valeur finie dans `[0, 1]` ; les valeurs non finies donnent `0`.
pub fn clamp_unit(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smoothstep_borne_et_seuil() {
        assert_eq!(smoothstep(0.0, 1.0, -1.0), 0.0);
        assert_eq!(smoothstep(0.0, 1.0, 2.0), 1.0);
        assert!((smoothstep(0.0, 1.0, 0.5) - 0.5).abs() < 1e-6);
        assert_eq!(smoothstep(1.0, 1.0, 0.99), 0.0);
        assert_eq!(smoothstep(1.0, 1.0, 1.0), 1.0);
        assert_eq!(smoothstep01(-1.0), 0.0);
        assert_eq!(smoothstep01(2.0), 1.0);
        assert!((smoothstep01(0.5) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn bornes_entieres_et_unitaires() {
        assert_eq!(clamp_coord(f32::NAN), 0);
        assert_eq!(clamp_coord(1.0e12), COORD_LIMIT as i32);
        assert_eq!(clamp_coord(-1.0e12), -(COORD_LIMIT as i32));
        assert_eq!(clamp_unit(f32::INFINITY), 0.0);
        assert_eq!(clamp_unit(2.0), 1.0);
        assert_eq!(clamp_unit(-1.0), 0.0);
    }
}
