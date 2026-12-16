//! Sources WGSL des pipelines de composition et de résolution.
//!
//! Deux modules volontairement séparés :
//!
//! 1. [`COMPOSITION_WGSL`] : passe de composition des calques dans une cible
//!    linéaire prémultipliée (`Rgba16Float`, ou `Rgba8Unorm` si l'adaptateur ne
//!    sait pas rendre dans un format flottant). Chaque calque est un quad plein
//!    écran : le shader convertit le pixel de sortie en coordonnées de contenu
//!    via une affiche affine pré-calculée côté CPU, échantillonne la texture
//!    RGBA8 du calque (exact au pixel pour une translation entière, bilinéaire
//!    prémultiplié autrement, avec décodage sRGB manuel), applique le masque
//!    alpha et l'opacité, puis écrit une couleur prémultipliée. Le mélange
//!    source-over est assuré par l'état de fusion prémultiplié du pipeline
//!    (`One`, `OneMinusSrcAlpha`) ; ajouter un mode de fusion revient à
//!    enregistrer un pipeline avec le même layout et un fragment dédié.
//! 2. [`RESOLVE_WGSL`] : passe de résolution finale vers `Rgba8UnormSrgb`
//!    (sRGB droit non prémultiplié), identique à la sortie de
//!    `imagin_core::compose_document` et au format `Frame::pixels`.

/// Passe de composition des calques (cible linéaire prémultipliée).
pub const COMPOSITION_WGSL: &str = r#"
struct Layer {
    // Affine pixel de sortie -> coordonnées locales du contenu :
    // x = content0.x * px + content0.y * py + content0.z
    // y = content1.x * px + content1.y * py + content1.z
    content0: vec4<f32>,
    content1: vec4<f32>,
    // Affine pixel de sortie -> espace source (vue du document : recadrage).
    source0: vec4<f32>,
    source1: vec4<f32>,
    // params0 = (content_w, content_h, mask_w, mask_h)
    params0: vec4<f32>,
    // params1 = (source_w, source_h, opacity, exact)
    params1: vec4<f32>,
    // params2 = (has_mask, clip_source, 0, 0)
    params2: vec4<f32>,
};

@group(0) @binding(0) var<uniform> layer: Layer;
@group(0) @binding(1) var content_tex: texture_2d<f32>;
@group(0) @binding(2) var mask_tex: texture_2d<f32>;

struct VertexOut {
    @builtin(position) position: vec4<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> VertexOut {
    var vertices = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    var out: VertexOut;
    out.position = vec4<f32>(vertices[index], 0.0, 1.0);
    return out;
}

fn srgb_channel_to_linear(value: f32) -> f32 {
    if (value <= 0.04045) {
        return value / 12.92;
    }
    return pow((value + 0.055) / 1.055, 2.4);
}

fn load_content(x: i32, y: i32) -> vec4<f32> {
    let width = i32(layer.params0.x);
    let height = i32(layer.params0.y);
    if (x < 0 || y < 0 || x >= width || y >= height) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    let texel = textureLoad(content_tex, vec2<i32>(x, y), 0);
    let rgb = vec3<f32>(
        srgb_channel_to_linear(texel.r),
        srgb_channel_to_linear(texel.g),
        srgb_channel_to_linear(texel.b),
    );
    // Linéaire prémultiplié (identique à `Rgba8::to_linear_premultiplied`).
    return vec4<f32>(rgb * texel.a, texel.a);
}

fn load_mask(x: i32, y: i32) -> f32 {
    let width = i32(layer.params0.z);
    let height = i32(layer.params0.w);
    if (x < 0 || y < 0 || x >= width || y >= height) {
        return 0.0;
    }
    // Le masque lit le canal rouge brut, sans décodage sRGB (contrat CPU).
    return textureLoad(mask_tex, vec2<i32>(x, y), 0).r;
}

fn sample_content_bilinear(point: vec2<f32>) -> vec4<f32> {
    let fx = point.x - 0.5;
    let fy = point.y - 0.5;
    let floor_x = floor(fx);
    let floor_y = floor(fy);
    let tx = fx - floor_x;
    let ty = fy - floor_y;
    let i0 = i32(floor_x);
    let j0 = i32(floor_y);
    let top = mix(load_content(i0, j0), load_content(i0 + 1, j0), tx);
    let bottom = mix(load_content(i0, j0 + 1), load_content(i0 + 1, j0 + 1), tx);
    return mix(top, bottom, ty);
}

fn sample_mask_bilinear(point: vec2<f32>) -> f32 {
    let fx = point.x - 0.5;
    let fy = point.y - 0.5;
    let floor_x = floor(fx);
    let floor_y = floor(fy);
    let tx = fx - floor_x;
    let ty = fy - floor_y;
    let i0 = i32(floor_x);
    let j0 = i32(floor_y);
    let top = mix(load_mask(i0, j0), load_mask(i0 + 1, j0), tx);
    let bottom = mix(load_mask(i0, j0 + 1), load_mask(i0 + 1, j0 + 1), tx);
    return mix(top, bottom, ty);
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let pixel = in.position.xy;

    if (layer.params2.y > 0.5) {
        let sx = layer.source0.x * pixel.x + layer.source0.y * pixel.y + layer.source0.z;
        let sy = layer.source1.x * pixel.x + layer.source1.y * pixel.y + layer.source1.z;
        if (sx < 0.0 || sy < 0.0 || sx >= layer.params1.x || sy >= layer.params1.y) {
            discard;
        }
    }

    let cx = layer.content0.x * pixel.x + layer.content0.y * pixel.y + layer.content0.z;
    let cy = layer.content1.x * pixel.x + layer.content1.y * pixel.y + layer.content1.z;
    let exact = layer.params1.w > 0.5;
    let has_mask = layer.params2.x > 0.5;

    var sample: vec4<f32>;
    var mask_value = 1.0;
    if (exact) {
        let ix = i32(floor(cx));
        let iy = i32(floor(cy));
        sample = load_content(ix, iy);
        if (has_mask) {
            mask_value = load_mask(ix, iy);
        }
    } else {
        let point = vec2<f32>(cx, cy);
        sample = sample_content_bilinear(point);
        if (has_mask) {
            mask_value = sample_mask_bilinear(point);
        }
    }

    if (sample.a <= 0.0 || mask_value <= 0.0) {
        discard;
    }
    let factor = layer.params1.z * mask_value;
    return sample * factor;
}
"#;

/// Passe de résolution : linéaire prémultiplié -> sRGB droit RGBA8.
pub const RESOLVE_WGSL: &str = r#"
@group(0) @binding(0) var source_tex: texture_2d<f32>;

struct VertexOut {
    @builtin(position) position: vec4<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> VertexOut {
    var vertices = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    var out: VertexOut;
    out.position = vec4<f32>(vertices[index], 0.0, 1.0);
    return out;
}

@fragment
fn resolve_main(in: VertexOut) -> @location(0) vec4<f32> {
    let coordinate = vec2<i32>(i32(floor(in.position.x)), i32(floor(in.position.y)));
    let value = textureLoad(source_tex, coordinate, 0);
    if (value.a <= 0.0) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    let straight = clamp(value.rgb / value.a, vec3<f32>(0.0), vec3<f32>(1.0));
    // La cible Rgba8UnormSrgb encode automatiquement le RGB linéaire en sRGB ;
    // l'alpha reste linéaire, comme dans `Rgba8::from_linear_premultiplied`.
    return vec4<f32>(straight, clamp(value.a, 0.0, 1.0));
}
"#;
