//! Sources WGSL des pipelines de composition, de groupes isolés, de réglages
//! et de résolution.
//!
//! Chaque passe lit le tampon accumulé (cible ping-pong linéaire prémultipliée
//! `Rgba16Float`, ou `Rgba8Unorm` en repli), évalue la source du calque (ou du
//! groupe / réglage), puis écrit le résultat composé dans l'autre cible. Les
//! 27 modes de fusion du catalogue sont évalués dans le shader (formules
//! identiques à `pixelity_core::blend::composite`, y compris les quatre modes
//! HSL), ce qui supprime la limite des états de fusion fixes de `wgpu`.
//!
//! Les réglages ponctuels sont évalués via une LUT 3D (`Rgba32Float`)
//! précalculée côté CPU par `AdjustmentOp::apply_pixel` (voir [`crate::lut`]) :
//! le shader échantillonne la LUT en trilinéaire et mélange le résultat au
//! tampon avec la même formule que le compositeur CPU (opacité, masque, mode
//! de fusion du calque de réglage). Les réglages spatiaux (halo > 0) ne sont
//! pas couverts et sont refusés en amont par une erreur typée.

/// Fonctions communes : décodage sRGB et les 27 modes de fusion.
const BLEND_WGSL: &str = r#"
fn srgb_channel_to_linear(value: f32) -> f32 {
    if (value <= 0.04045) {
        return value / 12.92;
    }
    return pow((value + 0.055) / 1.055, 2.4);
}

fn linear_channel_to_srgb(value: f32) -> f32 {
    if (value <= 0.0031308) {
        return value * 12.92;
    }
    return 1.055 * pow(value, 1.0 / 2.4) - 0.055;
}

fn luma_blend(color: vec3<f32>) -> f32 {
    return 0.3 * color.r + 0.59 * color.g + 0.11 * color.b;
}

fn saturation_blend(color: vec3<f32>) -> f32 {
    return max(color.r, max(color.g, color.b)) - min(color.r, min(color.g, color.b));
}

fn clip_color(color: vec3<f32>) -> vec3<f32> {
    let lum = luma_blend(color);
    let mn = min(color.r, min(color.g, color.b));
    let mx = max(color.r, max(color.g, color.b));
    var out = color;
    if (mn < 0.0 && abs(lum - mn) > 1.1920929e-7) {
        out = vec3<f32>(lum) + (out - vec3<f32>(lum)) * lum / (lum - mn);
    }
    if (mx > 1.0 && abs(mx - lum) > 1.1920929e-7) {
        out = vec3<f32>(lum) + (out - vec3<f32>(lum)) * (1.0 - lum) / (mx - lum);
    }
    return clamp(out, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn set_luminosity(color: vec3<f32>, destination: f32) -> vec3<f32> {
    let delta = destination - luma_blend(color);
    return clip_color(color + vec3<f32>(delta));
}

fn set_saturation(color: vec3<f32>, destination: f32) -> vec3<f32> {
    var order = array<u32, 3>(0u, 1u, 2u);
    for (var i = 0u; i < 2u; i = i + 1u) {
        for (var j = 0u; j < 2u - i; j = j + 1u) {
            let left = order[j];
            let right = order[j + 1u];
            if (color[left] > color[right]) {
                order[j] = right;
                order[j + 1u] = left;
            }
        }
    }
    let min_i = order[0];
    let mid_i = order[1];
    let max_i = order[2];
    var out = array<f32, 3>(0.0, 0.0, 0.0);
    if (color[max_i] > color[min_i]) {
        out[mid_i] = (color[mid_i] - color[min_i]) * destination / (color[max_i] - color[min_i]);
        out[max_i] = destination;
    } else {
        out[mid_i] = 0.0;
        out[max_i] = 0.0;
    }
    out[min_i] = 0.0;
    return vec3<f32>(out[0], out[1], out[2]);
}

fn screen_channel(cb: f32, cs: f32) -> f32 {
    return cb + cs - cb * cs;
}

fn hard_light_channel(cb: f32, cs: f32) -> f32 {
    if (cs <= 0.5) {
        return cb * (2.0 * cs);
    }
    return screen_channel(cb, 2.0 * cs - 1.0);
}

fn color_dodge_channel(cb: f32, cs: f32) -> f32 {
    if (cb <= 0.0) {
        return 0.0;
    }
    if (cs >= 1.0) {
        return 1.0;
    }
    return min(cb / (1.0 - cs), 1.0);
}

fn color_burn_channel(cb: f32, cs: f32) -> f32 {
    if (cb >= 1.0) {
        return 1.0;
    }
    if (cs <= 0.0) {
        return 0.0;
    }
    return 1.0 - min((1.0 - cb) / cs, 1.0);
}

fn soft_light_channel(cb: f32, cs: f32) -> f32 {
    if (cs <= 0.5) {
        return cb - (1.0 - 2.0 * cs) * cb * (1.0 - cb);
    }
    var d: f32;
    if (cb <= 0.25) {
        d = ((16.0 * cb - 12.0) * cb + 4.0) * cb;
    } else {
        d = sqrt(cb);
    }
    return cb + (2.0 * cs - 1.0) * (d - cb);
}

fn blend_color(mode: i32, cb: vec3<f32>, cs: vec3<f32>) -> vec3<f32> {
    switch (mode) {
        case 1: {
            // Darken
            return min(cb, cs);
        }
        case 2: {
            // Multiply
            return clamp(cb * cs, vec3<f32>(0.0), vec3<f32>(1.0));
        }
        case 3: {
            // ColorBurn
            return clamp(vec3<f32>(
                color_burn_channel(cb.r, cs.r),
                color_burn_channel(cb.g, cs.g),
                color_burn_channel(cb.b, cs.b),
            ), vec3<f32>(0.0), vec3<f32>(1.0));
        }
        case 4: {
            // LinearBurn
            return clamp(cb + cs - vec3<f32>(1.0), vec3<f32>(0.0), vec3<f32>(1.0));
        }
        case 5: {
            // DarkerColor
            if (luma_blend(cb) <= luma_blend(cs)) {
                return cb;
            }
            return cs;
        }
        case 6: {
            // Lighten
            return max(cb, cs);
        }
        case 7: {
            // Screen
            return clamp(vec3<f32>(
                screen_channel(cb.r, cs.r),
                screen_channel(cb.g, cs.g),
                screen_channel(cb.b, cs.b),
            ), vec3<f32>(0.0), vec3<f32>(1.0));
        }
        case 8: {
            // ColorDodge
            return clamp(vec3<f32>(
                color_dodge_channel(cb.r, cs.r),
                color_dodge_channel(cb.g, cs.g),
                color_dodge_channel(cb.b, cs.b),
            ), vec3<f32>(0.0), vec3<f32>(1.0));
        }
        case 9: {
            // LinearDodge
            return clamp(cb + cs, vec3<f32>(0.0), vec3<f32>(1.0));
        }
        case 10: {
            // LighterColor
            if (luma_blend(cb) >= luma_blend(cs)) {
                return cb;
            }
            return cs;
        }
        case 11: {
            // Overlay: hard_light(source=backdrop, backdrop=source)
            return clamp(vec3<f32>(
                hard_light_channel(cs.r, cb.r),
                hard_light_channel(cs.g, cb.g),
                hard_light_channel(cs.b, cb.b),
            ), vec3<f32>(0.0), vec3<f32>(1.0));
        }
        case 12: {
            // SoftLight
            return clamp(vec3<f32>(
                soft_light_channel(cb.r, cs.r),
                soft_light_channel(cb.g, cs.g),
                soft_light_channel(cb.b, cs.b),
            ), vec3<f32>(0.0), vec3<f32>(1.0));
        }
        case 13: {
            // HardLight
            return clamp(vec3<f32>(
                hard_light_channel(cb.r, cs.r),
                hard_light_channel(cb.g, cs.g),
                hard_light_channel(cb.b, cs.b),
            ), vec3<f32>(0.0), vec3<f32>(1.0));
        }
        case 14: {
            // VividLight
            var out: vec3<f32>;
            if (cs.r <= 0.5) {
                out.r = color_burn_channel(cb.r, 2.0 * cs.r);
            } else {
                out.r = color_dodge_channel(cb.r, 2.0 * (cs.r - 0.5));
            }
            if (cs.g <= 0.5) {
                out.g = color_burn_channel(cb.g, 2.0 * cs.g);
            } else {
                out.g = color_dodge_channel(cb.g, 2.0 * (cs.g - 0.5));
            }
            if (cs.b <= 0.5) {
                out.b = color_burn_channel(cb.b, 2.0 * cs.b);
            } else {
                out.b = color_dodge_channel(cb.b, 2.0 * (cs.b - 0.5));
            }
            return clamp(out, vec3<f32>(0.0), vec3<f32>(1.0));
        }
        case 15: {
            // LinearLight
            return clamp(cb + 2.0 * cs - vec3<f32>(1.0), vec3<f32>(0.0), vec3<f32>(1.0));
        }
        case 16: {
            // PinLight
            var out: vec3<f32>;
            if (cs.r <= 0.5) {
                out.r = min(cb.r, 2.0 * cs.r);
            } else {
                out.r = max(cb.r, 2.0 * (cs.r - 0.5));
            }
            if (cs.g <= 0.5) {
                out.g = min(cb.g, 2.0 * cs.g);
            } else {
                out.g = max(cb.g, 2.0 * (cs.g - 0.5));
            }
            if (cs.b <= 0.5) {
                out.b = min(cb.b, 2.0 * cs.b);
            } else {
                out.b = max(cb.b, 2.0 * (cs.b - 0.5));
            }
            return clamp(out, vec3<f32>(0.0), vec3<f32>(1.0));
        }
        case 17: {
            // HardMix
            return step(vec3<f32>(1.0), cb + cs);
        }
        case 18: {
            // Difference
            return clamp(abs(cb - cs), vec3<f32>(0.0), vec3<f32>(1.0));
        }
        case 19: {
            // Exclusion
            return clamp(cb + cs - 2.0 * cb * cs, vec3<f32>(0.0), vec3<f32>(1.0));
        }
        case 20: {
            // Subtract
            return clamp(cb - cs, vec3<f32>(0.0), vec3<f32>(1.0));
        }
        case 21: {
            // Divide
            let rx = select(1.0, clamp(cb.r / cs.r, 0.0, 1.0), cs.r > 0.0);
            let gx = select(1.0, clamp(cb.g / cs.g, 0.0, 1.0), cs.g > 0.0);
            let bx = select(1.0, clamp(cb.b / cs.b, 0.0, 1.0), cs.b > 0.0);
            return clamp(vec3<f32>(rx, gx, bx), vec3<f32>(0.0), vec3<f32>(1.0));
        }
        case 22: {
            // Hue
            return set_luminosity(set_saturation(cs, saturation_blend(cb)), luma_blend(cb));
        }
        case 23: {
            // Saturation
            return set_luminosity(set_saturation(cb, saturation_blend(cs)), luma_blend(cb));
        }
        case 24: {
            // Color
            return set_luminosity(cs, luma_blend(cb));
        }
        case 25: {
            // Luminosity
            return set_luminosity(cb, luma_blend(cs));
        }
        default: {
            // Normal et Traversant
            return cs;
        }
    }
}

fn composite_pixel(backdrop: vec4<f32>, source: vec4<f32>, mode: i32) -> vec4<f32> {
    if (source.a <= 0.0) {
        return backdrop;
    }
    if (backdrop.a <= 0.0) {
        return source;
    }
    if (mode == 0 || mode == 26) {
        let inverse = 1.0 - source.a;
        return vec4<f32>(
            source.rgb + backdrop.rgb * inverse,
            source.a + backdrop.a * inverse,
        );
    }
    let alpha_b = min(backdrop.a, 1.0);
    let alpha_s = min(source.a, 1.0);
    let blended = blend_color(mode, backdrop.rgb / backdrop.a, source.rgb / source.a);
    let weight_b = 1.0 - alpha_s;
    let weight_s = 1.0 - alpha_b;
    let weight_blend = alpha_s * alpha_b;
    let rgb = source.rgb * weight_s
        + backdrop.rgb * weight_b
        + blended * weight_blend;
    let alpha = alpha_s + alpha_b * (1.0 - alpha_s);
    return vec4<f32>(clamp(rgb, vec3<f32>(0.0), vec3<f32>(alpha)), alpha);
}

struct VertexOut {
    @builtin(position) position: vec4<f32>,
}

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
"#;

const COMPOSITION_BODY: &str = r#"
struct Layer {
    content0: vec4<f32>,
    content1: vec4<f32>,
    mask0: vec4<f32>,
    mask1: vec4<f32>,
    source0: vec4<f32>,
    source1: vec4<f32>,
    params0: vec4<f32>,
    params1: vec4<f32>,
    params2: vec4<f32>,
    mask_params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> layer: Layer;
@group(0) @binding(1) var backdrop_tex: texture_2d<f32>;
@group(0) @binding(2) var content_tex: texture_2d<f32>;
@group(0) @binding(3) var mask_tex: texture_2d<f32>;
@group(0) @binding(4) var clip_tex: texture_2d<f32>;

fn load_clip_alpha(coord: vec2<i32>) -> f32 {
    let dimensions = vec2<i32>(textureDimensions(clip_tex));
    let x = min(max(coord.x, 0), dimensions.x - 1);
    let y = min(max(coord.y, 0), dimensions.y - 1);
    return clamp(textureLoad(clip_tex, vec2<i32>(x, y), 0).a, 0.0, 1.0);
}

fn load_content(x: i32, y: i32) -> vec4<f32> {
    let width = i32(round(layer.params0.x));
    let height = i32(round(layer.params0.y));
    if (x < 0 || y < 0 || x >= width || y >= height) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    let texel = textureLoad(content_tex, vec2<i32>(x, y), 0);
    let rgb = vec3<f32>(
        srgb_channel_to_linear(texel.r),
        srgb_channel_to_linear(texel.g),
        srgb_channel_to_linear(texel.b),
    );
    return vec4<f32>(rgb * texel.a, texel.a);
}

fn load_mask(x: i32, y: i32) -> f32 {
    let width = i32(round(layer.params0.z));
    let height = i32(round(layer.params0.w));
    if (x < 0 || y < 0 || x >= width || y >= height) {
        return 0.0;
    }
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

fn layer_mask_effective(value: f32) -> f32 {
    var v = value;
    if (layer.mask_params.z > 0.5) {
        v = 1.0 - v;
    }
    return clamp(1.0 - layer.mask_params.x + layer.mask_params.x * v, 0.0, 1.0);
}

fn sample_layer_mask_feather(point: vec2<f32>) -> f32 {
    let r = layer.mask_params.y;
    let a = sample_mask_bilinear(point + vec2<f32>(-r, -r));
    let b = sample_mask_bilinear(point + vec2<f32>(0.0, -r));
    let c = sample_mask_bilinear(point + vec2<f32>(r, -r));
    let d = sample_mask_bilinear(point + vec2<f32>(-r, 0.0));
    let e = sample_mask_bilinear(point);
    let f = sample_mask_bilinear(point + vec2<f32>(r, 0.0));
    let g = sample_mask_bilinear(point + vec2<f32>(-r, r));
    let h = sample_mask_bilinear(point + vec2<f32>(0.0, r));
    let i = sample_mask_bilinear(point + vec2<f32>(r, r));
    return (a + 2.0 * b + c + 2.0 * d + 4.0 * e + 2.0 * f + g + 2.0 * h + i) / 16.0;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let pixel = in.position.xy;
    let coord = vec2<i32>(i32(floor(pixel.x)), i32(floor(pixel.y)));
    let backdrop = textureLoad(backdrop_tex, coord, 0);
    let clip_alpha = load_clip_alpha(coord);

    if (layer.params2.y > 0.5) {
        let sx = layer.source0.x * pixel.x + layer.source0.y * pixel.y + layer.source0.z;
        let sy = layer.source1.x * pixel.x + layer.source1.y * pixel.y + layer.source1.z;
        if (sx < 0.0 || sy < 0.0 || sx >= layer.params1.x || sy >= layer.params1.y) {
            return backdrop;
        }
    }

    let cx = layer.content0.x * pixel.x + layer.content0.y * pixel.y + layer.content0.z;
    let cy = layer.content1.x * pixel.x + layer.content1.y * pixel.y + layer.content1.z;
    let mx = layer.mask0.x * pixel.x + layer.mask0.y * pixel.y + layer.mask0.z;
    let my = layer.mask1.x * pixel.x + layer.mask1.y * pixel.y + layer.mask1.z;
    let exact = layer.params1.w > 0.5;
    let has_mask = layer.params2.x > 0.5;

    var sample: vec4<f32>;
    var mask_value = 1.0;
    if (exact) {
        let ix = i32(floor(cx));
        let iy = i32(floor(cy));
        sample = load_content(ix, iy);
    } else {
        let point = vec2<f32>(cx, cy);
        sample = sample_content_bilinear(point);
    }
    if (has_mask) {
        if (layer.mask_params.y > 0.0) {
            mask_value = sample_layer_mask_feather(vec2<f32>(mx, my));
        } else if (exact) {
            mask_value = load_mask(i32(floor(mx)), i32(floor(my)));
        } else {
            mask_value = sample_mask_bilinear(vec2<f32>(mx, my));
        }
        mask_value = layer_mask_effective(mask_value);
    }

    if (sample.a <= 0.0 || mask_value <= 0.0) {
        return backdrop;
    }
    let factor = clamp(layer.params1.z * mask_value * clip_alpha, 0.0, 1.0);
    if (factor <= 0.0) {
        return backdrop;
    }
    let source = sample * factor;
    let mode = i32(round(layer.params2.z));
    return composite_pixel(backdrop, source, mode);
}
"#;

const GROUP_BODY: &str = r#"
struct Group {
    mask0: vec4<f32>,
    mask1: vec4<f32>,
    params: vec4<f32>,
    flags: vec4<f32>,
    mask_params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> group: Group;
@group(0) @binding(1) var backdrop_tex: texture_2d<f32>;
@group(0) @binding(2) var group_tex: texture_2d<f32>;
@group(0) @binding(3) var mask_tex: texture_2d<f32>;
@group(0) @binding(4) var clip_tex: texture_2d<f32>;

fn load_clip_alpha(coord: vec2<i32>) -> f32 {
    let dimensions = vec2<i32>(textureDimensions(clip_tex));
    let x = min(max(coord.x, 0), dimensions.x - 1);
    let y = min(max(coord.y, 0), dimensions.y - 1);
    return clamp(textureLoad(clip_tex, vec2<i32>(x, y), 0).a, 0.0, 1.0);
}

fn load_mask(x: i32, y: i32) -> f32 {
    let width = i32(round(group.params.x));
    let height = i32(round(group.params.y));
    if (x < 0 || y < 0 || x >= width || y >= height) {
        return 0.0;
    }
    return textureLoad(mask_tex, vec2<i32>(x, y), 0).r;
}

fn sample_group_mask_bilinear(point: vec2<f32>) -> f32 {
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

fn sample_group_mask_feather(point: vec2<f32>) -> f32 {
    let r = group.mask_params.y;
    let a = sample_group_mask_bilinear(point + vec2<f32>(-r, -r));
    let b = sample_group_mask_bilinear(point + vec2<f32>(0.0, -r));
    let c = sample_group_mask_bilinear(point + vec2<f32>(r, -r));
    let d = sample_group_mask_bilinear(point + vec2<f32>(-r, 0.0));
    let e = sample_group_mask_bilinear(point);
    let f = sample_group_mask_bilinear(point + vec2<f32>(r, 0.0));
    let g = sample_group_mask_bilinear(point + vec2<f32>(-r, r));
    let h = sample_group_mask_bilinear(point + vec2<f32>(0.0, r));
    let i = sample_group_mask_bilinear(point + vec2<f32>(r, r));
    return (a + 2.0 * b + c + 2.0 * d + 4.0 * e + 2.0 * f + g + 2.0 * h + i) / 16.0;
}

fn group_mask_effective(value: f32) -> f32 {
    var v = value;
    if (group.mask_params.z > 0.5) {
        v = 1.0 - v;
    }
    return clamp(1.0 - group.mask_params.x + group.mask_params.x * v, 0.0, 1.0);
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let pixel = in.position.xy;
    let coord = vec2<i32>(i32(floor(pixel.x)), i32(floor(pixel.y)));
    let backdrop = textureLoad(backdrop_tex, coord, 0);
    let inner = textureLoad(group_tex, coord, 0);
    let clip_alpha = load_clip_alpha(coord);
    if (inner.a <= 0.0) {
        return backdrop;
    }
    var mask_value = 1.0;
    if (group.flags.x > 0.5) {
        let mx = group.mask0.x * pixel.x + group.mask0.y * pixel.y + group.mask0.z;
        let my = group.mask1.x * pixel.x + group.mask1.y * pixel.y + group.mask1.z;
        if (group.mask_params.y > 0.0) {
            mask_value = sample_group_mask_feather(vec2<f32>(mx, my));
        } else if (group.params.w > 0.5) {
            mask_value = load_mask(i32(floor(mx)), i32(floor(my)));
        } else {
            mask_value = sample_group_mask_bilinear(vec2<f32>(mx, my));
        }
        mask_value = group_mask_effective(mask_value);
    }
    let factor = clamp(group.params.z * mask_value * clip_alpha, 0.0, 1.0);
    if (factor <= 0.0) {
        return backdrop;
    }
    let source = inner * factor;
    let mode = i32(round(group.flags.y));
    return composite_pixel(backdrop, source, mode);
}
"#;

const ADJUSTMENT_BODY: &str = r#"
struct Adjustment {
    mask0: vec4<f32>,
    mask1: vec4<f32>,
    params: vec4<f32>,
    flags: vec4<f32>,
    mask_params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> adjustment: Adjustment;
@group(0) @binding(1) var backdrop_tex: texture_2d<f32>;
@group(0) @binding(2) var mask_tex: texture_2d<f32>;
@group(0) @binding(3) var lut_tex: texture_3d<f32>;
@group(0) @binding(4) var clip_tex: texture_2d<f32>;

fn load_clip_alpha(coord: vec2<i32>) -> f32 {
    let dimensions = vec2<i32>(textureDimensions(clip_tex));
    let x = min(max(coord.x, 0), dimensions.x - 1);
    let y = min(max(coord.y, 0), dimensions.y - 1);
    return clamp(textureLoad(clip_tex, vec2<i32>(x, y), 0).a, 0.0, 1.0);
}

fn load_mask(x: i32, y: i32) -> f32 {
    let width = i32(round(adjustment.params.x));
    let height = i32(round(adjustment.params.y));
    if (x < 0 || y < 0 || x >= width || y >= height) {
        return 0.0;
    }
    return textureLoad(mask_tex, vec2<i32>(x, y), 0).r;
}

fn lut_corner(x: i32, y: i32, z: i32) -> vec3<f32> {
    return textureLoad(lut_tex, vec3<i32>(x, y, z), 0).rgb;
}

fn sample_lut(rgb: vec3<f32>) -> vec3<f32> {
    let segments = i32(round(adjustment.flags.z));
    let encoded = vec3<f32>(
        linear_channel_to_srgb(clamp(rgb.r, 0.0, 1.0)),
        linear_channel_to_srgb(clamp(rgb.g, 0.0, 1.0)),
        linear_channel_to_srgb(clamp(rgb.b, 0.0, 1.0)),
    );
    let coord = clamp(encoded, vec3<f32>(0.0), vec3<f32>(1.0)) * f32(segments);
    let base = vec3<i32>(i32(floor(coord.x)), i32(floor(coord.y)), i32(floor(coord.z)));
    let upper = min(base + vec3<i32>(1), vec3<i32>(segments));
    let t = coord - vec3<f32>(base);
    let c000 = lut_corner(base.x, base.y, base.z);
    let c100 = lut_corner(upper.x, base.y, base.z);
    let c010 = lut_corner(base.x, upper.y, base.z);
    let c110 = lut_corner(upper.x, upper.y, base.z);
    let c001 = lut_corner(base.x, base.y, upper.z);
    let c101 = lut_corner(upper.x, base.y, upper.z);
    let c011 = lut_corner(base.x, upper.y, upper.z);
    let c111 = lut_corner(upper.x, upper.y, upper.z);
    let x00 = mix(c000, c100, t.x);
    let x10 = mix(c010, c110, t.x);
    let x01 = mix(c001, c101, t.x);
    let x11 = mix(c011, c111, t.x);
    let y0 = mix(x00, x10, t.y);
    let y1 = mix(x01, x11, t.y);
    return mix(y0, y1, t.z);
}

fn sample_adjustment_mask_bilinear(point: vec2<f32>) -> f32 {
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

fn sample_adjustment_mask_feather(point: vec2<f32>) -> f32 {
    let r = adjustment.mask_params.y;
    let a = sample_adjustment_mask_bilinear(point + vec2<f32>(-r, -r));
    let b = sample_adjustment_mask_bilinear(point + vec2<f32>(0.0, -r));
    let c = sample_adjustment_mask_bilinear(point + vec2<f32>(r, -r));
    let d = sample_adjustment_mask_bilinear(point + vec2<f32>(-r, 0.0));
    let e = sample_adjustment_mask_bilinear(point);
    let f = sample_adjustment_mask_bilinear(point + vec2<f32>(r, 0.0));
    let g = sample_adjustment_mask_bilinear(point + vec2<f32>(-r, r));
    let h = sample_adjustment_mask_bilinear(point + vec2<f32>(0.0, r));
    let i = sample_adjustment_mask_bilinear(point + vec2<f32>(r, r));
    return (a + 2.0 * b + c + 2.0 * d + 4.0 * e + 2.0 * f + g + 2.0 * h + i) / 16.0;
}

fn adjustment_mask_effective(value: f32) -> f32 {
    var v = value;
    if (adjustment.mask_params.z > 0.5) {
        v = 1.0 - v;
    }
    return clamp(1.0 - adjustment.mask_params.x + adjustment.mask_params.x * v, 0.0, 1.0);
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let pixel = in.position.xy;
    let coord = vec2<i32>(i32(floor(pixel.x)), i32(floor(pixel.y)));
    let original = textureLoad(backdrop_tex, coord, 0);
    let clip_alpha = load_clip_alpha(coord);
    if (original.a <= 0.0) {
        return original;
    }
    let straight = clamp(original.rgb / original.a, vec3<f32>(0.0), vec3<f32>(1.0));
    let adjusted_rgb = sample_lut(straight);
    var factor = adjustment.params.z * clip_alpha;
    if (adjustment.flags.x > 0.5) {
        let mx = adjustment.mask0.x * pixel.x + adjustment.mask0.y * pixel.y + adjustment.mask0.z;
        let my = adjustment.mask1.x * pixel.x + adjustment.mask1.y * pixel.y + adjustment.mask1.z;
        var mask_value = 0.0;
        if (adjustment.mask_params.y > 0.0) {
            mask_value = sample_adjustment_mask_feather(vec2<f32>(mx, my));
        } else if (adjustment.params.w > 0.5) {
            mask_value = load_mask(i32(floor(mx)), i32(floor(my)));
        } else {
            mask_value = sample_adjustment_mask_bilinear(vec2<f32>(mx, my));
        }
        factor *= adjustment_mask_effective(mask_value);
    }
    if (factor <= 0.0) {
        return original;
    }
    factor = clamp(factor, 0.0, 1.0);
    let mode = i32(round(adjustment.flags.y));
    var target_color: vec4<f32>;
    if (mode == 0 || mode == 26) {
        target_color = vec4<f32>(
            clamp(adjusted_rgb * original.a, vec3<f32>(0.0), vec3<f32>(original.a)),
            original.a,
        );
    } else {
        let blended = blend_color(
            mode,
            original.rgb / original.a,
            adjusted_rgb,
        );
        target_color = vec4<f32>(
            clamp(blended * original.a, vec3<f32>(0.0), vec3<f32>(original.a)),
            original.a,
        );
    }
    let mixed = original + (target_color - original) * factor;
    let alpha = clamp(mixed.a, 0.0, 1.0);
    return vec4<f32>(clamp(mixed.rgb, vec3<f32>(0.0), vec3<f32>(alpha)), alpha);
}
"#;

const RESOLVE_BODY: &str = r#"
@group(0) @binding(0) var source_tex: texture_2d<f32>;

@fragment
fn resolve_main(in: VertexOut) -> @location(0) vec4<f32> {
    let coordinate = vec2<i32>(i32(floor(in.position.x)), i32(floor(in.position.y)));
    let value = textureLoad(source_tex, coordinate, 0);
    if (value.a <= 0.0) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    let straight = clamp(value.rgb / value.a, vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(straight, clamp(value.a, 0.0, 1.0));
}

// Résolution directe en RGBA8 sRGB prémultiplié (cible Rgba8Unorm non sRGB) :
// l'encodage sRGB puis la pondération par alpha sont faits ici, ce qui supprime
// la passe CPU de prémultiplication plein cadre côté pont FFI.
@fragment
fn resolve_premultiplied_main(in: VertexOut) -> @location(0) vec4<f32> {
    let coordinate = vec2<i32>(i32(floor(in.position.x)), i32(floor(in.position.y)));
    let value = textureLoad(source_tex, coordinate, 0);
    let alpha = clamp(value.a, 0.0, 1.0);
    if (alpha <= 0.0) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    let straight = clamp(value.rgb / value.a, vec3<f32>(0.0), vec3<f32>(1.0));
    let encoded = vec3<f32>(
        linear_channel_to_srgb(straight.r),
        linear_channel_to_srgb(straight.g),
        linear_channel_to_srgb(straight.b),
    );
    return vec4<f32>(encoded * alpha, alpha);
}
"#;

/// Source WGSL complète de la passe de composition d'un calque.
pub(crate) fn composition_wgsl() -> String {
    format!("{BLEND_WGSL}\n{COMPOSITION_BODY}")
}

/// Source WGSL complète de la passe de composition d'un groupe isolé.
pub(crate) fn group_wgsl() -> String {
    format!("{BLEND_WGSL}\n{GROUP_BODY}")
}

/// Source WGSL complète de la passe d'un calque de réglage (LUT 3D).
pub(crate) fn adjustment_wgsl() -> String {
    format!("{BLEND_WGSL}\n{ADJUSTMENT_BODY}")
}

/// Source WGSL complète de la passe de résolution finale.
pub(crate) fn resolve_wgsl() -> String {
    format!("{BLEND_WGSL}\n{RESOLVE_BODY}")
}

const CANVAS_COPY_BODY: &str = r#"
@group(0) @binding(0) var source_tex: texture_2d<f32>;

@fragment
fn copy_main(in: VertexOut) -> @location(0) vec4<f32> {
    let coordinate = vec2<i32>(i32(floor(in.position.x)), i32(floor(in.position.y)));
    return textureLoad(source_tex, coordinate, 0);
}
"#;

const MIP_BODY: &str = r#"
@group(0) @binding(0) var previous_mip: texture_2d<f32>;
@group(0) @binding(1) var linear_sampler: sampler;

@fragment
fn mip_main(in: VertexOut) -> @location(0) vec4<f32> {
    let source_size = vec2<f32>(textureDimensions(previous_mip));
    let destination_size = max(floor(source_size * 0.5), vec2<f32>(1.0));
    let uv = in.position.xy / destination_size;
    return textureSampleLevel(previous_mip, linear_sampler, uv, 0.0);
}
"#;

const DISPLAY_BODY: &str = r#"
struct Display {
    sizes: vec4<f32>,
    mapping: vec4<f32>,
    params: vec4<f32>,
    checker: vec4<f32>,
};

@group(0) @binding(0) var<uniform> display: Display;
@group(0) @binding(1) var canvas_tex: texture_2d<f32>;
@group(0) @binding(2) var linear_sampler: sampler;
@group(0) @binding(3) var nearest_sampler: sampler;

fn checker_color(pixel: vec2<f32>) -> vec3<f32> {
    let cell_size = max(display.checker.x, 1.0);
    let cell = vec2<i32>(i32(floor(pixel.x / cell_size)), i32(floor(pixel.y / cell_size)));
    if (((cell.x + cell.y) & 1) == 1) {
        return vec3<f32>(display.checker.z);
    }
    return vec3<f32>(display.checker.y);
}

fn display_straight(pixel: vec2<f32>) -> vec4<f32> {
    let output_size = display.sizes.xy;
    let canvas_size = display.sizes.zw;
    let offset = pixel - output_size * 0.5;
    let cosine = display.params.x;
    let sine = display.params.y;
    // Rotation inverse autour du centre de la vue pour retrouver le document.
    let rotated = vec2<f32>(
        offset.x * cosine + offset.y * sine,
        -offset.x * sine + offset.y * cosine,
    );
    let doc = display.mapping.zw + vec2<f32>(
        rotated.x * display.mapping.x,
        rotated.y * display.mapping.y,
    );
    let inside = doc.x >= 0.0 && doc.y >= 0.0 && doc.x < canvas_size.x && doc.y < canvas_size.y;
    let checker_enabled = display.params.w > 0.5;

    if (!inside) {
        if (checker_enabled) {
            return vec4<f32>(checker_color(pixel), 1.0);
        }
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }

    let uv = doc / canvas_size;
    let filter_code = i32(round(display.params.z));
    var sample: vec4<f32>;
    if (filter_code == 0) {
        sample = textureSampleLevel(canvas_tex, nearest_sampler, uv, 0.0);
    } else if (filter_code == 1) {
        sample = textureSampleLevel(canvas_tex, linear_sampler, uv, 0.0);
    } else {
        let scale = max(display.mapping.x, display.mapping.y);
        let lod = max(log2(max(scale, 1.0)), 0.0);
        sample = textureSampleLevel(canvas_tex, linear_sampler, uv, lod);
    }

    if (checker_enabled) {
        let backdrop = checker_color(pixel);
        let alpha = sample.a + (1.0 - sample.a);
        let rgb = sample.rgb + backdrop * (1.0 - sample.a);
        return vec4<f32>(clamp(rgb, vec3<f32>(0.0), vec3<f32>(alpha)), clamp(alpha, 0.0, 1.0));
    }
    if (sample.a <= 0.0) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    let straight = clamp(sample.rgb / sample.a, vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(straight, clamp(sample.a, 0.0, 1.0));
}

@fragment
fn display_main(in: VertexOut) -> @location(0) vec4<f32> {
    return display_straight(in.position.xy);
}

// Affichage direct vers une cible RGBA8 non sRGB (transport FFI prémultiplié) :
// encodage sRGB puis pondération alpha dans le shader.
@fragment
fn display_premultiplied_main(in: VertexOut) -> @location(0) vec4<f32> {
    let value = display_straight(in.position.xy);
    let alpha = clamp(value.a, 0.0, 1.0);
    if (alpha <= 0.0) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    let straight = clamp(value.rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    let encoded = vec3<f32>(
        linear_channel_to_srgb(straight.r),
        linear_channel_to_srgb(straight.g),
        linear_channel_to_srgb(straight.b),
    );
    return vec4<f32>(encoded * alpha, alpha);
}
"#;

/// Source WGSL de la copie de la cible composée vers le niveau 0 du canevas.
pub(crate) fn canvas_copy_wgsl() -> String {
    format!("{BLEND_WGSL}\n{CANVAS_COPY_BODY}")
}

/// Source WGSL de la génération d'un niveau de mip par réduction linéaire.
pub(crate) fn mip_wgsl() -> String {
    format!("{BLEND_WGSL}\n{MIP_BODY}")
}

const CHECKER_BODY: &str = r#"
struct CheckerUniforms {
    params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> checker: CheckerUniforms;

@fragment
fn checker_main(in: VertexOut) -> @location(0) vec4<f32> {
    let cell_size = max(checker.params.x, 1.0);
    let cell = vec2<i32>(
        i32(floor(in.position.x / cell_size)),
        i32(floor(in.position.y / cell_size)),
    );
    let odd = ((cell.x + cell.y) & 1) == 1;
    let value = select(checker.params.y, checker.params.z, odd);
    return vec4<f32>(value, value, value, 1.0);
}
"#;

/// Source WGSL de la passe de damier seule (document vide).
pub(crate) fn checker_wgsl() -> String {
    format!("{BLEND_WGSL}\n{CHECKER_BODY}")
}

/// Source WGSL de la passe d'affichage du canevas mipmappé.
pub(crate) fn display_wgsl() -> String {
    format!("{BLEND_WGSL}\n{DISPLAY_BODY}")
}
