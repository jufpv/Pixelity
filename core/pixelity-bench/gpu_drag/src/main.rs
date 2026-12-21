//! Mesure de fluidité des déplacements de calques GPU (`wgpu`) vs CPU (M9).
//!
//! ```sh
//! cargo run --manifest-path core/pixelity-bench/gpu_drag/Cargo.toml --release --bin gpu_drag_bench -- --help
//! ```
//!
//! Pour chaque couple (taille de viewport, taille de calque déplacé), le
//! binaire construit un document 12 MP réaliste et GPU-compatible :
//! - fond raster 4000 × 3000 (12 MP, sRGB) ;
//! - calque raster déplacé (taille variable) avec masque alpha de même taille ;
//! - styles/texte absents : le moteur GPU ne les prend pas encore en charge
//!   (erreur typée `gpu_unsupported`), le document reste donc dans le périmètre
//!   GPU (raster, masque, transformation affine, vue, mode Normal).
//!
//! Chaque échantillon de déplacement est une nouvelle version du document
//! (translation diagonale fractionnaire, révision incrémentée, dirty plein
//! document comme le fait `SessionState::touch`). On chronomètre uniquement
//! `Renderer::render_viewport` (composition + résolution + readback inclus),
//! en release, et on calcule p50/p95/p99, fps équivalents et le coût froid de
//! transfert (upload initial des textures + readback). Un proxy wgpu séparé
//! mesure le coût de readback (copie texture → tampon aligné 256 octets +
//! map/poll + déballage des lignes).
//!
//! Si aucun adaptateur GPU n'est disponible, le binaire affiche un message et
//! se termine avec le code 0 (skip), en écrivant éventuellement un JSON
//! `status: "skipped_gpu_unavailable"`.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;

use pixelity_app::ports::{Frame, RenderRequest, Renderer};
use pixelity_core::{
    Affine, ContentMap, DocModel, Layer, LayerKind, Rect, Rgba8, TileGrid, Viewport,
};
use pixelity_render_cpu::CpuRenderer;
use pixelity_render_gpu::wgpu;
use pixelity_render_gpu::{GpuCapabilities, GpuRenderer};

const DOC_WIDTH: u32 = 4000;
const DOC_HEIGHT: u32 = 3000;
const VIEWPORTS: &[(u32, u32, &str)] = &[(1600, 900, "1600x900"), (1200, 800, "1200x800")];
const LAYER_SIZES: &[(u32, u32, &str)] = &[
    (1024, 1024, "small-1024x1024"),
    (2048, 2048, "medium-2048x2048"),
    (4000, 3000, "full-4000x3000"),
];
const DEFAULT_FRAMES: usize = 60;
const DEFAULT_WARMUP: usize = 4;

struct Args {
    frames: usize,
    warmup: usize,
    json: Option<String>,
    help: bool,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            frames: DEFAULT_FRAMES,
            warmup: DEFAULT_WARMUP,
            json: None,
            help: false,
        }
    }
}

impl Args {
    fn parse() -> Result<Self, String> {
        let mut args = Self::default();
        let mut iter = std::env::args().skip(1);
        while let Some(argument) = iter.next() {
            match argument.as_str() {
                "--help" | "-h" => args.help = true,
                "--frames" | "--warmup" | "--json" => {
                    let value = iter
                        .next()
                        .ok_or_else(|| format!("{argument} attend une valeur"))?;
                    match argument.as_str() {
                        "--frames" => {
                            args.frames = value
                                .parse::<usize>()
                                .map_err(|_| format!("--frames : entier invalide {value:?}"))?;
                            if args.frames == 0 {
                                return Err("--frames doit être supérieur à zéro".to_string());
                            }
                        }
                        "--warmup" => {
                            args.warmup = value
                                .parse::<usize>()
                                .map_err(|_| format!("--warmup : entier invalide {value:?}"))?;
                        }
                        "--json" => args.json = Some(value),
                        _ => unreachable!(),
                    }
                }
                other => return Err(format!("argument inconnu : {other:?} (essayer --help)")),
            }
        }
        Ok(args)
    }

    fn usage() -> &'static str {
        "gpu_drag_bench — fluidité des déplacements de calques GPU vs CPU (M9)

Usage : gpu_drag_bench [OPTIONS]

Options :
  --frames N       échantillons de déplacement mesurés par cas (défaut 60)
  --warmup N       frames d'échauffement ignorées, 0 accepté (défaut 4)
  --json CHEMIN    écrit le JSON des mesures dans CHEMIN
  --help, -h       affiche cette aide

Document : fond raster 12 MP 4000×3000 + calque raster déplacé (1024², 2048²,
4000×3000) avec masque alpha, viewports 1600×900 et 1200×800. Le temps mesure
Renderer::render_viewport (composition + readback) en release. Code 0 sans
adaptateur GPU (skip)."
    }
}

#[derive(Clone, Copy, Debug)]
struct Stats {
    min: f64,
    p50: f64,
    p95: f64,
    p99: f64,
    max: f64,
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let position = (sorted.len() - 1) as f64 * p;
    let lower = position.floor() as usize;
    let upper = position.ceil() as usize;
    let fraction = position - lower as f64;
    sorted[lower] + (sorted[upper] - sorted[lower]) * fraction
}

impl Stats {
    fn from_samples(samples: &[f64]) -> Self {
        let mut sorted = samples.to_vec();
        sorted.sort_by(|a, b| a.total_cmp(b));
        let min = sorted.first().copied().unwrap_or(0.0);
        let max = sorted.last().copied().unwrap_or(0.0);
        Self {
            min,
            p50: percentile(&sorted, 0.50),
            p95: percentile(&sorted, 0.95),
            p99: percentile(&sorted, 0.99),
            max,
        }
    }
}

fn fps_from_ms(ms: f64) -> f64 {
    if ms > 0.0 {
        1000.0 / ms
    } else {
        0.0
    }
}

#[derive(Clone, Debug)]
struct CaseResult {
    name: String,
    viewport_width: u32,
    viewport_height: u32,
    layer_width: u32,
    layer_height: u32,
    layer_label: &'static str,
    renderer: &'static str,
    frames: usize,
    stats: Stats,
    fps_p50: f64,
    fps_p95: f64,
    cold_ms: f64,
    readback_bytes: u64,
    upload_bytes: u64,
    distinct_frames: usize,
    draw_count: usize,
    has_mask: bool,
}

#[derive(Clone, Debug)]
struct ReadbackProxy {
    viewport_width: u32,
    viewport_height: u32,
    bytes: u64,
    padded_bytes: u64,
    iterations: usize,
    stats: Stats,
}

fn synthetic_background_pixel(x: u32, y: u32) -> Rgba8 {
    if x < DOC_WIDTH / 10 && y < DOC_HEIGHT / 10 {
        return Rgba8::new(210, 90, 40, 255);
    }
    if x >= DOC_WIDTH * 9 / 10 && y < DOC_HEIGHT / 12 {
        return Rgba8::new(30, 60, 180, 255);
    }
    let gx = x * 180 / DOC_WIDTH;
    let gy = y * 150 / DOC_HEIGHT;
    let checker = ((x / 24 + y / 24) % 2) * 28;
    let stripes = ((x * 3 + y) / 19 % 4) * 12;
    let r = (35 + gx * 3 / 4 + checker + stripes).min(255) as u8;
    let g = (45 + gy + checker / 2 + stripes).min(255) as u8;
    let b = (80 + (gx + gy) / 2 + stripes).min(255) as u8;
    Rgba8::new(r, g, b, 255)
}

fn build_background() -> TileGrid {
    TileGrid::from_fn(DOC_WIDTH, DOC_HEIGHT, synthetic_background_pixel)
}

fn synthetic_layer_pixel(x: u32, y: u32, width: u32, height: u32) -> Rgba8 {
    let u = x * 255 / width.max(1);
    let v = y * 255 / height.max(1);
    let checker = ((x / 32 + y / 32) % 2) * 34;
    let stripe = ((x + 2 * y) / 23 % 5) * 10;
    let r = (60 + u * 2 / 3 + checker + stripe).min(255) as u8;
    let g = (40 + v * 2 / 3 + checker / 2 + stripe).min(255) as u8;
    let b = (110 + (u + v) / 3 + stripe).min(255) as u8;
    Rgba8::new(r, g, b, 255)
}

fn build_layer_grid(width: u32, height: u32) -> TileGrid {
    TileGrid::from_fn(width, height, |x, y| {
        synthetic_layer_pixel(x, y, width, height)
    })
}

fn synthetic_mask_pixel(x: u32, y: u32, width: u32, height: u32) -> Rgba8 {
    // Masque alpha réaliste : bord adouci sur 64 px + dégradé diagonal
    // déterministe ; canal rouge lu brut par le GPU et le CPU.
    let edge = x
        .min(width.saturating_sub(1).saturating_sub(x))
        .min(y.min(height.saturating_sub(1).saturating_sub(y)));
    let feather = (edge.min(64) * 4).min(255);
    let wave = 90 + ((x * 3 + y * 5) % 166);
    let value = ((feather * wave) / 255).clamp(1, 255) as u8;
    Rgba8::new(value, value, value, 255)
}

fn build_mask_grid(width: u32, height: u32) -> TileGrid {
    TileGrid::from_fn(width, height, |x, y| {
        synthetic_mask_pixel(x, y, width, height)
    })
}

fn checksum(pixels: &[u8]) -> u64 {
    // Empreinte rapide et déterministe (stride premier pour couvrir la frame
    // sans hacher les 5,76 Mo à chaque échantillon).
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for index in (0..pixels.len()).step_by(97) {
        hash ^= u64::from(pixels[index]);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    if let Some(&last) = pixels.last() {
        hash ^= u64::from(last);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn validate_frame(frame: &Frame, width: u32, height: u32, label: &str) -> Result<(), String> {
    let expected = width as usize * height as usize * 4;
    if frame.width != width || frame.height != height || frame.pixels.len() != expected {
        return Err(format!(
            "{label} : frame {}×{} ({} octets) au lieu de {width}×{height} ({expected})",
            frame.width,
            frame.height,
            frame.pixels.len()
        ));
    }
    let has_visible = frame
        .pixels
        .iter()
        .skip(3)
        .step_by(4)
        .any(|alpha| *alpha != 0);
    if !has_visible {
        return Err(format!("{label} : frame entièrement transparente"));
    }
    Ok(())
}

struct DragScenario {
    background: Arc<TileGrid>,
    moved: Arc<TileGrid>,
    mask: Arc<TileGrid>,
    layer_width: u32,
    layer_height: u32,
}

impl DragScenario {
    fn build_docs(&self, viewport: Viewport, total: usize, revision_base: u64) -> Vec<DocModel> {
        let mut content = ContentMap::new();
        content.set_raster("background", Arc::clone(&self.background));
        content.set_raster("moved", Arc::clone(&self.moved));
        content.set_mask("moved", Arc::clone(&self.mask));

        let background = Layer::new("background", "Fond 12 MP", LayerKind::Raster);
        let vp_x = viewport.x as f32;
        let vp_y = viewport.y as f32;
        let vp_w = viewport.out_width as f32;
        let vp_h = viewport.out_height as f32;
        let layer_w = self.layer_width as f32;
        let layer_h = self.layer_height as f32;
        let start_center_x = vp_x + vp_w * 0.5 - vp_w * 0.30 + 0.25;
        let start_center_y = vp_y + vp_h * 0.5 - vp_h * 0.22 + 0.35;
        let end_center_x = vp_x + vp_w * 0.5 + vp_w * 0.30 - 0.15;
        let end_center_y = vp_y + vp_h * 0.5 + vp_h * 0.22 - 0.25;
        let start_x = start_center_x - layer_w * 0.5;
        let start_y = start_center_y - layer_h * 0.5;
        let end_x = end_center_x - layer_w * 0.5;
        let end_y = end_center_y - layer_h * 0.5;

        let mut docs = Vec::with_capacity(total);
        for index in 0..total {
            let t = if total > 1 {
                index as f32 / (total - 1) as f32
            } else {
                0.0
            };
            let tx = start_x + (end_x - start_x) * t;
            let ty = start_y + (end_y - start_y) * t;
            let mut moved = Layer::new("moved", "Calque déplacé", LayerKind::Raster)
                .with_transform(Affine::translation(tx, ty));
            moved.has_mask = true;
            let layers = [moved, background.clone()];
            docs.push(DocModel::from_layers(
                DOC_WIDTH,
                DOC_HEIGHT,
                &layers,
                &content,
                revision_base + index as u64,
            ));
        }
        docs
    }
}

struct MeasuredFrameSet {
    stats: Stats,
    cold_ms: f64,
    distinct_frames: usize,
}

fn measure_renderer(
    renderer: &mut dyn Renderer,
    docs: &[DocModel],
    viewport: Viewport,
    warmup: usize,
    label: &str,
) -> Result<MeasuredFrameSet, String> {
    let request_for = |doc: &DocModel| RenderRequest {
        viewport,
        dirty: vec![Rect::from_size(doc.width, doc.height)],
    };

    let started = Instant::now();
    let cold_frame = renderer
        .render_viewport(&docs[0], &request_for(&docs[0]))
        .map_err(|error| format!("{label} : frame froide : {error}"))?;
    let cold_ms = started.elapsed().as_secs_f64() * 1_000.0;
    validate_frame(&cold_frame, viewport.out_width, viewport.out_height, label)?;

    let warm_count = warmup.max(1);
    for (index, doc) in docs.iter().enumerate().take(warm_count).skip(1) {
        let frame = renderer
            .render_viewport(doc, &request_for(doc))
            .map_err(|error| format!("{label} : échauffement {index} : {error}"))?;
        validate_frame(&frame, viewport.out_width, viewport.out_height, label)?;
    }

    let mut samples = Vec::with_capacity(docs.len() - warm_count);
    let mut hashes = BTreeSet::new();
    for (index, doc) in docs.iter().enumerate().skip(warm_count) {
        let request = request_for(doc);
        let started = Instant::now();
        let frame = renderer
            .render_viewport(doc, &request)
            .map_err(|error| format!("{label} : frame {index} : {error}"))?;
        let elapsed = started.elapsed().as_secs_f64() * 1_000.0;
        validate_frame(&frame, viewport.out_width, viewport.out_height, label)?;
        hashes.insert(checksum(&frame.pixels));
        samples.push(elapsed);
    }
    if samples.is_empty() {
        return Err(format!("{label} : aucun échantillon mesuré"));
    }
    Ok(MeasuredFrameSet {
        stats: Stats::from_samples(&samples),
        cold_ms,
        distinct_frames: hashes.len(),
    })
}

fn create_readback_probe() -> Result<(wgpu::Device, wgpu::Queue), String> {
    let backends = wgpu::Backends::PRIMARY | wgpu::Backends::GL | wgpu::Backends::DX12;
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        force_fallback_adapter: false,
        compatible_surface: None,
        ..Default::default()
    }))
    .map_err(|error| format!("readback : aucun adaptateur : {error}"))?;
    let limits = adapter.limits();
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("pixelity gpu drag readback probe"),
        required_features: wgpu::Features::empty(),
        required_limits: limits,
        ..Default::default()
    }))
    .map_err(|error| format!("readback : périphérique impossible : {error}"))?;
    Ok((device, queue))
}

fn readback_once(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    buffer: &wgpu::Buffer,
    width: u32,
    height: u32,
    padded_bytes_per_row: u32,
) -> Result<Vec<u8>, String> {
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("pixelity gpu drag readback encoder"),
    });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_bytes_per_row),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(std::iter::once(encoder.finish()));
    let slice = buffer.slice(..);
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = sender.send(result);
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .map_err(|error| format!("readback : poll : {error}"))?;
    receiver
        .recv()
        .map_err(|error| format!("readback : canal map : {error}"))?
        .map_err(|error| format!("readback : map : {error:?}"))?;
    let row_bytes = width as usize * 4;
    let stride = padded_bytes_per_row as usize;
    let mut pixels = vec![0u8; row_bytes * height as usize];
    {
        let view = slice
            .get_mapped_range()
            .map_err(|error| format!("readback : plage mappée : {error}"))?;
        for row in 0..height as usize {
            let source = row * stride;
            let destination = row * row_bytes;
            pixels[destination..destination + row_bytes]
                .copy_from_slice(&view[source..source + row_bytes]);
        }
    }
    buffer.unmap();
    Ok(pixels)
}

fn measure_readback_proxies(
    viewports: &[(u32, u32, &str)],
    iterations: usize,
) -> Result<Vec<ReadbackProxy>, String> {
    let (device, queue) = create_readback_probe()?;
    let mut results = Vec::new();
    for &(width, height, _label) in viewports {
        let padded_bytes_per_row = (width * 4).div_ceil(256) * 256;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("pixelity gpu drag readback target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("pixelity gpu drag readback buffer"),
            size: u64::from(padded_bytes_per_row) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        for _ in 0..4 {
            let _ = readback_once(
                &device,
                &queue,
                &texture,
                &buffer,
                width,
                height,
                padded_bytes_per_row,
            )?;
        }
        let mut samples = Vec::with_capacity(iterations);
        for _ in 0..iterations {
            let started = Instant::now();
            let _ = readback_once(
                &device,
                &queue,
                &texture,
                &buffer,
                width,
                height,
                padded_bytes_per_row,
            )?;
            samples.push(started.elapsed().as_secs_f64() * 1_000.0);
        }
        results.push(ReadbackProxy {
            viewport_width: width,
            viewport_height: height,
            bytes: u64::from(width) * u64::from(height) * 4,
            padded_bytes: u64::from(padded_bytes_per_row) * u64::from(height),
            iterations: samples.len(),
            stats: Stats::from_samples(&samples),
        });
    }
    Ok(results)
}

fn gpu_label(capabilities: &GpuCapabilities) -> String {
    format!(
        "{:?} / {} / {}",
        capabilities.backend, capabilities.adapter_name, capabilities.driver
    )
}

fn json_escape(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '"' => escaped.push_str("\\\""),
            '\\' => escaped.push_str("\\\\"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            other => escaped.push(other),
        }
    }
    escaped
}

fn write_json(
    path: &str,
    payload_status: &str,
    skip_reason: Option<&str>,
    args: &Args,
    capabilities: Option<&GpuCapabilities>,
    cases: &[CaseResult],
    readback: &[ReadbackProxy],
) -> Result<(), String> {
    let mut out = String::new();
    let _ = writeln!(out, "{{");
    let _ = writeln!(out, "  \"schema\": \"pixelity-gpu-drag-v1\",");
    let _ = writeln!(out, "  \"status\": \"{}\",", json_escape(payload_status));
    if let Some(reason) = skip_reason {
        let _ = writeln!(out, "  \"reason\": \"{}\",", json_escape(reason));
    }
    let _ = writeln!(out, "  \"document\": {{");
    let _ = writeln!(
        out,
        "    \"width\": {DOC_WIDTH}, \"height\": {DOC_HEIGHT}, \"background\": \"raster 12 MP\", \"moved_layer\": \"raster + masque alpha\", \"styles_text_supported_by_gpu\": false"
    );
    let _ = writeln!(out, "  }},");
    let _ = writeln!(out, "  \"protocol\": {{");
    let _ = writeln!(
        out,
        "    \"frames\": {}, \"warmup\": {}, \"movement\": \"translation diagonale fractionnaire\", \"dirty\": \"plein document à chaque échantillon\", \"timed\": \"Renderer::render_viewport (composition + résolution + readback)\"",
        args.frames, args.warmup
    );
    let _ = writeln!(out, "  }},");
    if let Some(capabilities) = capabilities {
        let blend_modes: Vec<String> = capabilities
            .blend_modes
            .iter()
            .map(|mode| format!("\"{}\"", json_escape(mode.id())))
            .collect();
        let _ = writeln!(out, "  \"capabilities\": {{");
        let _ = writeln!(out, "    \"backend\": \"{:?}\",", capabilities.backend);
        let _ = writeln!(
            out,
            "    \"adapter_name\": \"{}\",",
            json_escape(&capabilities.adapter_name)
        );
        let _ = writeln!(
            out,
            "    \"driver\": \"{}\",",
            json_escape(&capabilities.driver)
        );
        let _ = writeln!(
            out,
            "    \"driver_info\": \"{}\",",
            json_escape(&capabilities.driver_info)
        );
        let _ = writeln!(
            out,
            "    \"device_type\": \"{:?}\",",
            capabilities.device_type
        );
        let _ = writeln!(
            out,
            "    \"intermediate_format\": \"{:?}\",",
            capabilities.intermediate_format
        );
        let _ = writeln!(
            out,
            "    \"max_texture_dimension_2d\": {},",
            capabilities.max_texture_dimension_2d
        );
        let _ = writeln!(out, "    \"blend_modes\": [{}],", blend_modes.join(", "));
        let _ = writeln!(
            out,
            "    \"output_format\": \"{}\"",
            json_escape(capabilities.output_format)
        );
        let _ = writeln!(out, "  }},");
    } else {
        let _ = writeln!(out, "  \"capabilities\": null,");
    }
    let _ = writeln!(out, "  \"cases\": [");
    for (index, case) in cases.iter().enumerate() {
        let comma = if index + 1 == cases.len() { "" } else { "," };
        let _ = writeln!(out, "    {{");
        let _ = writeln!(out, "      \"name\": \"{}\",", json_escape(&case.name));
        let _ = writeln!(
            out,
            "      \"viewport_width\": {}, \"viewport_height\": {},",
            case.viewport_width, case.viewport_height
        );
        let _ = writeln!(
            out,
            "      \"layer_width\": {}, \"layer_height\": {}, \"layer_label\": \"{}\",",
            case.layer_width,
            case.layer_height,
            json_escape(case.layer_label)
        );
        let _ = writeln!(
            out,
            "      \"renderer\": \"{}\", \"has_mask\": {},",
            case.renderer, case.has_mask
        );
        let _ = writeln!(out, "      \"frames\": {},", case.frames);
        let _ = writeln!(
            out,
            "      \"p50_ms\": {:.4}, \"p95_ms\": {:.4}, \"p99_ms\": {:.4}, \"min_ms\": {:.4}, \"max_ms\": {:.4},",
            case.stats.p50, case.stats.p95, case.stats.p99, case.stats.min, case.stats.max
        );
        let _ = writeln!(
            out,
            "      \"fps_p50\": {:.2}, \"fps_p95\": {:.2},",
            case.fps_p50, case.fps_p95
        );
        let _ = writeln!(
            out,
            "      \"cold_frame_ms\": {:.4}, \"readback_bytes\": {}, \"upload_bytes\": {},",
            case.cold_ms, case.readback_bytes, case.upload_bytes
        );
        let _ = writeln!(
            out,
            "      \"distinct_frames\": {}, \"draw_count\": {}",
            case.distinct_frames, case.draw_count
        );
        let _ = writeln!(out, "    }}{comma}");
    }
    let _ = writeln!(out, "  ],");
    let _ = writeln!(out, "  \"readback_proxy\": [");
    for (index, proxy) in readback.iter().enumerate() {
        let comma = if index + 1 == readback.len() { "" } else { "," };
        let _ = writeln!(out, "    {{");
        let _ = writeln!(
            out,
            "      \"viewport_width\": {}, \"viewport_height\": {}, \"bytes\": {}, \"padded_bytes\": {},",
            proxy.viewport_width, proxy.viewport_height, proxy.bytes, proxy.padded_bytes
        );
        let _ = writeln!(
            out,
            "      \"iterations\": {}, \"p50_ms\": {:.4}, \"p95_ms\": {:.4}, \"p99_ms\": {:.4}",
            proxy.iterations, proxy.stats.p50, proxy.stats.p95, proxy.stats.p99
        );
        let _ = writeln!(out, "    }}{comma}");
    }
    let _ = writeln!(out, "  ]");
    let _ = writeln!(out, "}}");

    if let Some(parent) = std::path::Path::new(path).parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("création du dossier {parent:?} : {error}"))?;
        }
    }
    fs::write(path, out.as_bytes()).map_err(|error| format!("écriture de {path:?} : {error}"))
}

fn write_skip_json(path: &str, args: &Args, reason: &str) -> Result<(), String> {
    write_json(
        path,
        "skipped_gpu_unavailable",
        Some(reason),
        args,
        None,
        &[],
        &[],
    )
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("gpu_drag_bench : erreur : {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let args = Args::parse()?;
    if args.help {
        println!("{}", Args::usage());
        return Ok(());
    }

    let gpu_probe = match GpuRenderer::new() {
        Ok(renderer) => renderer,
        Err(error) if error.is_unavailable() => {
            let reason = error.to_string();
            println!(
                "gpu_drag_bench : aucun adaptateur GPU exploitable ({reason}) — mesure ignorée (skip, code 0)."
            );
            if let Some(path) = &args.json {
                write_skip_json(path, &args, &reason)?;
            }
            return Ok(());
        }
        Err(error) => return Err(format!("initialisation GPU : {error}")),
    };
    let capabilities = gpu_probe.capabilities().clone();
    drop(gpu_probe);

    let setup_started = Instant::now();
    let background = Arc::new(build_background());
    let mut scenarios = Vec::new();
    for &(layer_width, layer_height, label) in LAYER_SIZES {
        let moved = Arc::new(build_layer_grid(layer_width, layer_height));
        let mask = Arc::new(build_mask_grid(layer_width, layer_height));
        scenarios.push((
            label,
            DragScenario {
                background: Arc::clone(&background),
                moved,
                mask,
                layer_width,
                layer_height,
            },
        ));
    }
    println!(
        "gpu_drag_bench — GPU : {} (format intermédiaire {:?}, max texture {} px)",
        gpu_label(&capabilities),
        capabilities.intermediate_format,
        capabilities.max_texture_dimension_2d
    );
    println!(
        "Préparation des grilles 12 MP + calques/masques en {:.1} ms (hors mesure)",
        setup_started.elapsed().as_secs_f64() * 1_000.0
    );
    println!(
        "Protocole : {} frames mesurées, {} échauffement(s), dirty plein document, viewports {:?}",
        args.frames,
        args.warmup,
        VIEWPORTS
            .iter()
            .map(|(w, h, _)| format!("{w}×{h}"))
            .collect::<Vec<_>>()
    );

    let warm_count = args.warmup.max(1);
    let total_docs = warm_count + args.frames;
    let mut cases = Vec::new();
    let mut revision_base = 1u64;

    for &(viewport_width, viewport_height, viewport_label) in VIEWPORTS {
        let viewport = Viewport {
            x: f64::from(DOC_WIDTH - viewport_width) / 2.0,
            y: f64::from(DOC_HEIGHT - viewport_height) / 2.0,
            width: f64::from(viewport_width),
            height: f64::from(viewport_height),
            out_width: viewport_width,
            out_height: viewport_height,
        };
        for (layer_label, scenario) in &scenarios {
            let docs = scenario.build_docs(viewport, total_docs, revision_base);
            revision_base += total_docs as u64 + 1;
            let readback_bytes = u64::from(viewport_width) * u64::from(viewport_height) * 4;
            let upload_bytes = u64::from(DOC_WIDTH) * u64::from(DOC_HEIGHT) * 4
                + 2 * u64::from(scenario.layer_width) * u64::from(scenario.layer_height) * 4;

            // GPU
            let name = format!("drag/{viewport_label}/{layer_label}/gpu");
            let mut gpu =
                GpuRenderer::new().map_err(|error| format!("{name} : création GPU : {error}"))?;
            let measured = measure_renderer(&mut gpu, &docs, viewport, args.warmup, &name)?;
            let draw_count = gpu.last_draw_count();
            if draw_count != 2 {
                return Err(format!(
                    "{name} : {draw_count} calques dessinés au lieu de 2"
                ));
            }
            let gpu_case = CaseResult {
                name,
                viewport_width,
                viewport_height,
                layer_width: scenario.layer_width,
                layer_height: scenario.layer_height,
                layer_label,
                renderer: "gpu",
                frames: args.frames,
                stats: measured.stats,
                fps_p50: fps_from_ms(measured.stats.p50),
                fps_p95: fps_from_ms(measured.stats.p95),
                cold_ms: measured.cold_ms,
                readback_bytes,
                upload_bytes,
                distinct_frames: measured.distinct_frames,
                draw_count,
                has_mask: true,
            };
            print_case(&gpu_case);
            cases.push(gpu_case);

            // CPU
            let name = format!("drag/{viewport_label}/{layer_label}/cpu");
            let mut cpu = CpuRenderer::new();
            let measured = measure_renderer(&mut cpu, &docs, viewport, args.warmup, &name)?;
            let cpu_case = CaseResult {
                name,
                viewport_width,
                viewport_height,
                layer_width: scenario.layer_width,
                layer_height: scenario.layer_height,
                layer_label,
                renderer: "cpu",
                frames: args.frames,
                stats: measured.stats,
                fps_p50: fps_from_ms(measured.stats.p50),
                fps_p95: fps_from_ms(measured.stats.p95),
                cold_ms: measured.cold_ms,
                readback_bytes,
                upload_bytes,
                distinct_frames: measured.distinct_frames,
                draw_count: 0,
                has_mask: true,
            };
            print_case(&cpu_case);
            cases.push(cpu_case);
        }
    }

    let readback = measure_readback_proxies(VIEWPORTS, 30)?;
    for proxy in &readback {
        println!(
            "  readback proxy {}×{} : {:.3} Mo, p50 {:.3} ms, p95 {:.3} ms, p99 {:.3} ms",
            proxy.viewport_width,
            proxy.viewport_height,
            proxy.bytes as f64 / (1024.0 * 1024.0),
            proxy.stats.p50,
            proxy.stats.p95,
            proxy.stats.p99
        );
    }

    println!("\nSynthèse des gains GPU vs CPU (p95) :");
    for &(viewport_width, viewport_height, viewport_label) in VIEWPORTS {
        for (layer_label, _) in &scenarios {
            let gpu = cases.iter().find(|case| {
                case.renderer == "gpu"
                    && case.viewport_width == viewport_width
                    && case.viewport_height == viewport_height
                    && case.layer_label == *layer_label
            });
            let cpu = cases.iter().find(|case| {
                case.renderer == "cpu"
                    && case.viewport_width == viewport_width
                    && case.viewport_height == viewport_height
                    && case.layer_label == *layer_label
            });
            if let (Some(gpu), Some(cpu)) = (gpu, cpu) {
                let speedup = cpu.stats.p95 / gpu.stats.p95.max(1e-9);
                println!(
                    "  {viewport_label} / {layer_label} : CPU p95 {:.2} ms → GPU p95 {:.2} ms (×{:.2})",
                    cpu.stats.p95, gpu.stats.p95, speedup
                );
            }
        }
    }

    if let Some(path) = &args.json {
        write_json(
            path,
            "ok",
            None,
            &args,
            Some(&capabilities),
            &cases,
            &readback,
        )?;
        println!("\nJSON écrit dans {path}");
    }
    Ok(())
}

fn print_case(case: &CaseResult) {
    println!(
        "  {:<56} p50 {:>7.3} ms  p95 {:>7.3} ms  p99 {:>7.3} ms  {} fps(p95)  froid {:.2} ms  frames distinctes {}/{}",
        case.name,
        case.stats.p50,
        case.stats.p95,
        case.stats.p99,
        case.fps_p95.round(),
        case.cold_ms,
        case.distinct_frames,
        case.frames
    );
}
