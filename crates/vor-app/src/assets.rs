//! Overlay texture/atlas asset loaders and map file loader for `vor-app`.

use std::path::{Path, PathBuf};

use vor_core::World;
use vor_render::compass::CompassOverlay;
use vor_render::goods::{GoodsIconQuad, GoodsIconsOverlay};
use vor_render::relief::ReliefIconsOverlay;

/// Resolves the Voronia `assets/` directory portably across packaged installs
/// (Linux FHS `/usr/share/voronia/assets`, AppImage `../share/voronia/assets`,
/// Windows portable `<exe_dir>/assets`), `VORONIA_ASSETS_DIR`, working directory,
/// and dev `cargo run` workspaces.
pub fn resolve_assets_dir() -> PathBuf {
    if let Ok(env_dir) = std::env::var("VORONIA_ASSETS_DIR") {
        let p = PathBuf::from(env_dir);
        if p.is_dir() {
            return p;
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            let next_to_exe = exe_dir.join("assets");
            if next_to_exe.is_dir() {
                return next_to_exe;
            }
            let fhs_relative = exe_dir
                .join("..")
                .join("share")
                .join("voronia")
                .join("assets");
            if fhs_relative.is_dir() {
                return fhs_relative;
            }
        }
    }
    for sys in [
        "/usr/share/voronia/assets",
        "/usr/local/share/voronia/assets",
    ] {
        let p = PathBuf::from(sys);
        if p.is_dir() {
            return p;
        }
    }
    let cwd = PathBuf::from("assets");
    if cwd.is_dir() {
        return cwd;
    }
    [env!("CARGO_MANIFEST_DIR"), "..", "..", "assets"]
        .iter()
        .collect()
}

/// Resolves a relative path inside Voronia's `assets/` directory.
pub fn asset_path(rel: &str) -> PathBuf {
    resolve_assets_dir().join(rel)
}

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
    let textures_dir = resolve_assets_dir().join("textures");
    let jpg = textures_dir.join(format!("{name}.jpg"));
    let asset_path = if jpg.exists() {
        jpg
    } else {
        let png = textures_dir.join(format!("{name}.png"));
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
    let asset_path = resolve_assets_dir()
        .join("textures")
        .join("ocean")
        .join(format!("{name}.png"));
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
    let asset_path = resolve_assets_dir()
        .join("textures")
        .join("relief")
        .join("atlas.png");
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
    let asset_path = resolve_assets_dir()
        .join("textures")
        .join("goods")
        .join("atlas.png");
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
    let asset_path = resolve_assets_dir().join("textures").join("compass.png");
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
