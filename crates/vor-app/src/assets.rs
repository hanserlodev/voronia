//! Overlay texture/atlas asset loaders and map file loader for `vor-app`.

use std::path::{Path, PathBuf};

use vor_core::World;
use vor_render::compass::CompassOverlay;
use vor_render::goods::{GoodsIconQuad, GoodsIconsOverlay};
use vor_render::relief::ReliefIconsOverlay;

/// Loads a `.vorn` or `.map` world file from disk.
pub fn load_world_file(path: &Path) -> anyhow::Result<World> {
    if path.extension().is_some_and(|e| e == "vorn") {
        let (world, _meta) =
            vor_format::load::load(path).map_err(|e| anyhow::anyhow!("load .vorn: {e}"))?;
        Ok(world)
    } else {
        let bytes = std::fs::read(path)?;
        let raw = vor_import::mapfile::raw::parse(&bytes)
            .map_err(|e| anyhow::anyhow!("parse .map: {e}"))?;
        Ok(vor_import::mapfile::Loader::load(&raw)
            .map_err(|e| anyhow::anyhow!("Loader::load: {e}"))?
            .world)
    }
}

/// Loads a texture overlay from `assets/textures/{name}.{jpg,png}`.
#[allow(clippy::too_many_arguments)]
pub fn load_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    format: wgpu::TextureFormat,
    msaa_count: u32,
    world_min: [f32; 2],
    world_max: [f32; 2],
    camera_layout: &wgpu::BindGroupLayout,
    name: &str,
) -> Option<vor_render::TextureOverlay> {
    if name == "none" || name == "None" || name.is_empty() {
        return None;
    }
    let asset_path: PathBuf = [
        env!("CARGO_MANIFEST_DIR"),
        "..",
        "..",
        "assets",
        "textures",
        &format!("{}.jpg", name),
    ]
    .iter()
    .collect();
    let asset_path = if asset_path.exists() {
        asset_path
    } else {
        let png: PathBuf = [
            env!("CARGO_MANIFEST_DIR"),
            "..",
            "..",
            "assets",
            "textures",
            &format!("{}.png", name),
        ]
        .iter()
        .collect();
        if png.exists() {
            png
        } else {
            tracing::warn!("texture not found: {name}");
            return None;
        }
    };
    match image::ImageReader::open(&asset_path) {
        Ok(reader) => match reader.decode() {
            Ok(img) => {
                let rgba = img.to_rgba8();
                let (w, h) = rgba.dimensions();
                tracing::info!("loaded texture: {name} ({w}x{h})");
                Some(vor_render::TextureOverlay::new(
                    device,
                    queue,
                    format,
                    w,
                    h,
                    &rgba,
                    msaa_count,
                    world_min,
                    world_max,
                    camera_layout,
                ))
            }
            Err(e) => {
                tracing::warn!("failed to decode texture {name}: {e}");
                None
            }
        },
        Err(e) => {
            tracing::warn!("failed to open texture {name}: {e}");
            None
        }
    }
}

/// Loads an ocean tile pattern from `assets/textures/ocean/{name}.png`
/// (FMG `#oceanPattern`, drawn at 20% opacity over the ocean base).
#[allow(clippy::too_many_arguments)]
pub fn load_ocean_pattern(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    format: wgpu::TextureFormat,
    msaa_count: u32,
    world_min: [f32; 2],
    world_max: [f32; 2],
    camera_layout: &wgpu::BindGroupLayout,
    name: &str,
) -> Option<vor_render::OceanPatternOverlay> {
    let asset_path: PathBuf = [
        env!("CARGO_MANIFEST_DIR"),
        "..",
        "..",
        "assets",
        "textures",
        "ocean",
        &format!("{}.png", name),
    ]
    .iter()
    .collect();
    let rgba = match image::ImageReader::open(&asset_path) {
        Ok(reader) => match reader.decode() {
            Ok(img) => img.to_rgba8(),
            Err(e) => {
                tracing::warn!("failed to decode ocean pattern {name}: {e}");
                return None;
            }
        },
        Err(e) => {
            tracing::warn!("ocean pattern not found: {} ({e})", asset_path.display());
            return None;
        }
    };
    let (w, h) = rgba.dimensions();
    tracing::info!("loaded ocean pattern: {name} ({w}x{h})");
    Some(vor_render::OceanPatternOverlay::new(
        device,
        queue,
        format,
        w,
        h,
        &rgba,
        msaa_count,
        world_min,
        world_max,
        camera_layout,
        0.2,
    ))
}

/// Empty `HeightmapMesh` placeholder for fixed layer slots rendered via
/// dedicated overlay pipelines.
pub fn empty_heightmap_mesh() -> vor_render::HeightmapMesh {
    vor_render::HeightmapMesh {
        vertices: Vec::new(),
        indices: Vec::new(),
        bounds_min: [0.0; 2],
        bounds_max: [0.0; 2],
    }
}

/// Loads the relief symbol atlas (`assets/textures/relief/atlas.png`).
#[allow(clippy::too_many_arguments)]
pub fn load_relief_atlas(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    format: wgpu::TextureFormat,
    msaa_count: u32,
    camera_layout: &wgpu::BindGroupLayout,
    icons: &[vor_render::relief::ReliefIcon],
) -> Option<ReliefIconsOverlay> {
    let asset_path: PathBuf = [
        env!("CARGO_MANIFEST_DIR"),
        "..",
        "..",
        "assets",
        "textures",
        "relief",
        "atlas.png",
    ]
    .iter()
    .collect();
    let rgba = match image::ImageReader::open(&asset_path) {
        Ok(reader) => match reader.decode() {
            Ok(img) => img.to_rgba8(),
            Err(e) => {
                tracing::warn!("failed to decode relief atlas: {e}");
                return None;
            }
        },
        Err(e) => {
            tracing::warn!("relief atlas not found: {} ({e})", asset_path.display());
            return None;
        }
    };
    let (w, h) = rgba.dimensions();
    Some(ReliefIconsOverlay::new(
        device,
        queue,
        format,
        w,
        h,
        &rgba,
        msaa_count,
        camera_layout,
        icons,
    ))
}

/// Loads the goods symbol atlas (`assets/textures/goods/atlas.png`).
#[allow(clippy::too_many_arguments)]
pub fn load_goods_atlas(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    format: wgpu::TextureFormat,
    msaa_count: u32,
    camera_layout: &wgpu::BindGroupLayout,
    quads: &[GoodsIconQuad],
) -> Option<GoodsIconsOverlay> {
    let asset_path: PathBuf = [
        env!("CARGO_MANIFEST_DIR"),
        "..",
        "..",
        "assets",
        "textures",
        "goods",
        "atlas.png",
    ]
    .iter()
    .collect();
    let rgba = match image::ImageReader::open(&asset_path) {
        Ok(reader) => match reader.decode() {
            Ok(img) => img.to_rgba8(),
            Err(e) => {
                tracing::warn!("failed to decode goods atlas: {e}");
                return None;
            }
        },
        Err(e) => {
            tracing::warn!("goods atlas not found: {} ({e})", asset_path.display());
            return None;
        }
    };
    let (w, h) = rgba.dimensions();
    Some(GoodsIconsOverlay::new(
        device,
        queue,
        format,
        w,
        h,
        &rgba,
        msaa_count,
        camera_layout,
        quads,
    ))
}

/// Loads the compass rose core texture (`assets/textures/compass.png`).
#[allow(clippy::too_many_arguments)]
pub fn load_compass_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    format: wgpu::TextureFormat,
    msaa_count: u32,
    camera_layout: &wgpu::BindGroupLayout,
) -> Option<CompassOverlay> {
    let asset_path: PathBuf = [
        env!("CARGO_MANIFEST_DIR"),
        "..",
        "..",
        "assets",
        "textures",
        "compass.png",
    ]
    .iter()
    .collect();
    let rgba = match image::ImageReader::open(&asset_path) {
        Ok(reader) => match reader.decode() {
            Ok(img) => img.to_rgba8(),
            Err(e) => {
                tracing::warn!("failed to decode compass texture: {e}");
                return None;
            }
        },
        Err(e) => {
            tracing::warn!("compass texture not found: {} ({e})", asset_path.display());
            return None;
        }
    };
    let (w, h) = rgba.dimensions();
    tracing::info!("loaded compass texture: {w}x{h}");
    Some(CompassOverlay::new(
        device,
        queue,
        format,
        w,
        h,
        &rgba,
        msaa_count,
        camera_layout,
    ))
}
