#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]
mod assets;
mod layer_sync;
mod png_export;
mod svg_export;
mod ui;
pub mod worldgen;

use assets::{
    empty_heightmap_mesh, load_compass_texture, load_goods_atlas, load_ocean_pattern,
    load_relief_atlas, load_texture, load_world_file,
};

use egui_wgpu::Renderer as EguiRenderer;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;
use thiserror::Error;
use tracing::info;
use vor_core::World;
use vor_edit::EditBuffer;
use vor_render::biome::{
    biome_colors_from_catalog, build_biome_coast_fill, build_biome_isolines_meshes,
    prepend_coast_fill,
};
use vor_render::border::{build_border_mesh, BorderKind};
use vor_render::burg::{build_burg_icons_mesh, burg_label_style};
use vor_render::cells::build_cell_wireframe;
use vor_render::coastline::{build_fractal_landmass_mesh, FractalSettings};
use vor_render::compass::CompassOverlay;
use vor_render::coordinates::{build_coordinate_graticule, GraticuleLabel};
use vor_render::culture_layer::{build_culture_mesh, build_culture_stroke_mesh};
use vor_render::goods::{
    build_goods_burg_plates, build_goods_icon_circles_mesh, goods_icon_quads, BurgPlateLabel,
    GoodsIconsOverlay,
};
use vor_render::grid::build_grid_lines;
use vor_render::heightmap::HeightmapMesh;
use vor_render::ice_layer::build_ice_meshes;
use vor_render::lakes::build_lake_meshes;
use vor_render::layers::LayerFlags;
use vor_render::marker_layer::{build_marker_emoji_mesh, build_marker_pins};
use vor_render::population_layer::build_population_bars_mesh;
use vor_render::precipitation::build_precipitation_mesh;
use vor_render::province_layer::build_province_mesh;
use vor_render::relief::{build_relief_instances, ReliefIconsOverlay, ReliefSettings};
use vor_render::religion_layer::build_religion_mesh;
use vor_render::river::build_river_mesh;
use vor_render::route_layer::build_route_group_meshes;
use vor_render::ruler_layer::build_ruler_layer;
use vor_render::state_labels::{
    build_label_mesh, compute_state_label_paths, measure_letter, rasterize_strips,
    StateLabelsOverlay,
};
use vor_render::state_layer::build_state_mesh;
use vor_render::temperature::build_temperature_mesh;
use vor_render::trade_animation::TradeAnimator;
use vor_render::zone_layer::build_zone_hatch_mesh;
use vor_render::{Camera, Renderer};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{Window, WindowId};

#[derive(Debug, Error)]
pub enum AppError {
    #[error("winit: {0}")]
    Winit(String),
    #[error(transparent)]
    Wgpu(#[from] wgpu::SurfaceError),
    #[error("render: {0}")]
    Render(String),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
}

pub struct ViewerConfig {
    pub map_path: PathBuf,
    pub world: World,
    pub mesh: HeightmapMesh,
    pub show_welcome: bool,
}

const PANEL_WIDTH: f32 = 292.0;

pub fn run(cfg: ViewerConfig) -> Result<(), AppError> {
    let event_loop = EventLoop::new().map_err(|e| AppError::Winit(e.to_string()))?;
    let mut app = App {
        cfg: Some(cfg),
        state: None,
        last_world: None,
        undo_stack: Vec::new(),
        redo_stack: Vec::new(),
    };
    event_loop
        .run_app(&mut app)
        .map_err(|e| AppError::Winit(e.to_string()))?;
    Ok(())
}

struct App {
    cfg: Option<ViewerConfig>,
    state: Option<State>,
    /// Snapshot of the last committed world (for undo/redo).
    last_world: Option<World>,
    undo_stack: Vec<World>,
    redo_stack: Vec<World>,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, _event_loop: &ActiveEventLoop) {
        if self.state.is_some() {
            return;
        }
        let cfg = self.cfg.take().expect("cfg consumed twice");

        info!(
            "available wgpu adapters: {:?}",
            pollster::block_on(list_adapters())
        );

        let window = Arc::new(
            _event_loop
                .create_window(
                    Window::default_attributes()
                        .with_title(format!("Voronia -- {}", cfg.map_path.display()))
                        .with_inner_size(PhysicalSize::new(1280, 800)),
                )
                .expect("create_window"),
        );

        self.last_world = Some(cfg.world.clone());
        let state = pollster::block_on(init_state(window, cfg));
        self.state = Some(state);
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        let (pending, pending_load, reload, snapshot, undo, redo) = {
            let Some(state) = self.state.as_mut() else {
                return;
            };
            if let Err(e) = state.handle_window_event(event_loop, &event) {
                tracing::error!("handle_window_event: {e}");
            }
            let snap = std::mem::take(&mut state.snapshot_requested);
            (
                state.pending_new_map.take(),
                state.pending_load_path.take(),
                state.reload_requested,
                snap,
                state.undo_requested,
                state.redo_requested,
            )
        };

        if let Some(request) = pending {
            self.start_new_map(request);
        } else if let Some(path) = pending_load {
            self.load_map_from_path(path);
        } else if undo {
            self.undo();
        } else if redo {
            self.redo();
        } else if reload {
            self.reload_state();
        } else if snapshot {
            if let Some(state) = self.state.as_ref() {
                let world = state.world.clone();
                if let Some(previous) = self.last_world.replace(world.clone()) {
                    if previous != world {
                        self.undo_stack.push(previous);
                        if self.undo_stack.len() > 20 {
                            self.undo_stack.remove(0);
                        }
                        self.redo_stack.clear();
                    }
                }
            }
        }
    }
}

impl App {
    /// Recreates the GPU state from the current world after an edit.
    fn reload_state(&mut self) {
        let Some(state) = self.state.as_ref() else {
            return;
        };
        let world = state.world.clone();
        if let Some(previous) = self.last_world.replace(world.clone()) {
            if previous != world {
                self.undo_stack.push(previous);
                if self.undo_stack.len() > 20 {
                    self.undo_stack.remove(0);
                }
                self.redo_stack.clear();
            }
        }
        self.reload_with_world(world);
    }

    fn undo(&mut self) {
        let Some(previous) = self.undo_stack.pop() else {
            return;
        };
        if let Some(state) = self.state.as_ref() {
            self.redo_stack.push(state.world.clone());
        }
        self.last_world = Some(previous.clone());
        self.reload_with_world(previous);
    }

    fn redo(&mut self) {
        let Some(next) = self.redo_stack.pop() else {
            return;
        };
        if let Some(state) = self.state.as_ref() {
            self.undo_stack.push(state.world.clone());
        }
        self.last_world = Some(next.clone());
        self.reload_with_world(next);
    }

    /// Rebuilds the GPU state from `world` while preserving camera, layer flags
    /// and selected tab.
    fn reload_with_world(&mut self, world: World) {
        let Some(state) = self.state.as_ref() else {
            return;
        };
        let window = state.window.clone();
        let map_path = state.map_path.clone();
        let camera = state.camera;
        let layer_flags = state.layer_flags.clone();
        let active_tab = state.active_tab;
        let picked_cell = state.picked_cell;
        let overviews = state.overviews.clone();
        let tool_state = state.tool_state.clone();
        let has_unsaved_changes = state.has_unsaved_changes;
        let autosave_enabled = state.autosave_enabled;

        let mesh = build_fractal_landmass_mesh(
            &world.pack.vertices,
            &world.pack.features,
            world.grid.width,
            world.grid.height,
            |_feat| [1.0, 1.0, 1.0, 1.0],
            &FractalSettings {
                seed: worldgen::seed_number(&world.header.seed),
                ..Default::default()
            },
        );
        let cfg = ViewerConfig {
            map_path,
            world,
            mesh,
            show_welcome: false,
        };
        self.state = None;
        let mut new_state = pollster::block_on(init_state(window.clone(), cfg));
        new_state.camera = camera;
        new_state.layer_flags = layer_flags;
        new_state.active_tab = active_tab;
        new_state.picked_cell = picked_cell;
        new_state.overviews = overviews;
        new_state.tool_state = tool_state;
        new_state.has_unsaved_changes = has_unsaved_changes;
        new_state.autosave_enabled = autosave_enabled;
        self.state = Some(new_state);
        window.request_redraw();
    }

    /// Generates a new world and rebuilds the viewer state in place.
    fn start_new_map(&mut self, request: worldgen::NewMapRequest) {
        if self.state.is_none() {
            return;
        }

        match worldgen::generate_world(&request) {
            Ok(world) => {
                if let Err(e) = worldgen::validate_world(&world) {
                    tracing::error!("generated world is invalid: {e}");
                    return;
                }
                tracing::info!(
                    "generated new map (seed {}): {} cultures, {} states, {} burgs",
                    world.header.seed,
                    world.cultures.len().saturating_sub(1),
                    world.states.len().saturating_sub(1),
                    world.burgs.len().saturating_sub(1)
                );
                self.last_world = Some(world.clone());
                self.undo_stack.clear();
                self.redo_stack.clear();
                self.reload_with_world(world);
            }
            Err(e) => tracing::error!("native generation failed: {e}"),
        }
    }

    /// Loads a `.map` or `.vorn` file from disk and replaces the active world.
    fn load_map_from_path(&mut self, path: PathBuf) {
        if self.state.is_none() {
            return;
        }
        match load_world_file(&path) {
            Ok(world) => {
                let states_n = world.states.len().saturating_sub(1);
                let burgs_n = world.burgs.len().saturating_sub(1);
                tracing::info!(
                    "loaded map {}: {} states, {} burgs",
                    path.display(),
                    states_n,
                    burgs_n
                );
                let fname = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("map")
                    .to_string();
                if let Some(state) = self.state.as_mut() {
                    state.map_path = path.clone();
                    state
                        .window
                        .set_title(&format!("Voronia -- {}", path.display()));
                }
                self.last_world = Some(world.clone());
                self.undo_stack.clear();
                self.redo_stack.clear();
                self.reload_with_world(world);
                if let Some(state) = self.state.as_mut() {
                    state
                        .camera
                        .frame_bounds(state.mesh_bounds_min, state.mesh_bounds_max);
                    state.last_text_key = None;
                    state.status_banner = Some((
                        format!("Loaded {fname} ({states_n} states, {burgs_n} burgs)"),
                        false,
                    ));
                }
            }
            Err(e) => {
                let msg = format!("Failed to load {}: {e}", path.display());
                tracing::error!("{msg}");
                if let Some(state) = self.state.as_mut() {
                    state.status_banner = Some((msg, true));
                    state.window.request_redraw();
                }
            }
        }
    }
}

struct State {
    renderer: Renderer,
    egui_ctx: egui::Context,
    egui_winit: egui_winit::State,
    egui_renderer: EguiRenderer,
    camera: Camera,
    mesh_bounds_min: [f32; 2],
    mesh_bounds_max: [f32; 2],
    map_path: PathBuf,
    cursor_screen: [f32; 2],
    pan_active: bool,
    pan_last: Option<[f32; 2]>,
    last_frame: Instant,
    world: World,
    layer_flags: LayerFlags,
    picked_cell: Option<usize>,
    hover_cell: Option<usize>,
    autosave_enabled: bool,
    autosave_interval: f32,
    last_autosave: Instant,
    has_unsaved_changes: bool,
    edit_buffer: EditBuffer,
    tool_state: ui::ToolState,
    overviews: ui::OverviewsState,
    emblem_cache: ui::EmblemTextureCache,
    emblem_editor: ui::EmblemsEditorState,
    dirty: bool,
    dirty_flags: vor_render::layers::DirtyFlags,
    snapshot_requested: bool,
    style_dirty: bool,
    active_tab: ui::TabId,
    show_export_modal: bool,
    show_save_modal: bool,
    show_load_modal: bool,
    show_new_modal: bool,
    show_welcome_modal: bool,
    show_sidebar: bool,
    /// Physical-pixel `[x, y, w, h]` of the unobstructed map viewport
    /// (excluding the top bar and collapsible left sidebar).
    map_viewport_px: [f32; 4],
    /// "New Map" dialog fields + pending generation request.
    new_map_form: ui::NewMapForm,
    pending_new_map: Option<worldgen::NewMapRequest>,
    pending_load_path: Option<PathBuf>,
    load_path_input: String,
    /// `(message, is_error)` displayed in the top status bar for user feedback.
    status_banner: Option<(String, bool)>,
    texture_name: String,
    /// FMG `data-x`/`data-y` paper shift, world units.
    texture_shift: [f32; 2],
    // ---- Style state (Fase C) ----
    heightmap_scheme: vor_render::heightmap::HeightmapScheme,
    heightmap_terracing: f32,
    heightmap_skip: u8,
    heightmap_relax: usize,
    heightmap_curved: bool,
    grid_pattern: String,
    grid_scale: f32,
    grid_dx: f32,
    grid_dy: f32,
    relief_density: f32,
    relief_size: f32,
    relief_set: String,
    biomes_opacity: f32,
    texture_overlay: Option<vor_render::TextureOverlay>,
    /// FMG `#oceanPattern`: tiled pattern image over the ocean base.
    ocean_pattern: Option<vor_render::OceanPatternOverlay>,
    /// FMG `#terrain`: relief icons atlas overlay.
    relief_overlay: Option<ReliefIconsOverlay>,
    /// FMG `#tempLabels`: isotherm label anchors (world px + °C).
    temp_labels: Vec<vor_render::temperature::TemperatureLabel>,
    /// FMG `temperatureScale` select (°C default).
    temp_unit: vor_render::temperature::TempUnit,
    /// FMG `g#wind` direction glyphs (world px).
    wind_glyphs: Vec<vor_render::precipitation::WindGlyph>,
    /// FMG `#goodsIcons` symbol quads (atlas overlay).
    goods_overlay: Option<GoodsIconsOverlay>,
    /// FMG `#goodsBurgs` plate symbol quads (atlas overlay, zoom-gated).
    goods_plate_overlay: Option<GoodsIconsOverlay>,
    /// FMG `#goodsBurgs` value labels (world px).
    goods_plate_labels: Vec<BurgPlateLabel>,
    /// FMG `#markers` emoji labels (world px).
    marker_emoji_overlay: Option<StateLabelsOverlay>,
    /// FMG `#ruler` distance labels (world px).
    ruler_labels: Vec<vor_render::ruler_layer::RulerLabel>,
    /// FMG `#compass` rose core overlay.
    compass_overlay: Option<CompassOverlay>,
    /// FMG `#labels > #states`: curved text overlay (rebuilt per zoom bucket).
    state_labels_overlay: Option<StateLabelsOverlay>,
    state_labels_bucket: i32,
    label_font_bytes: Vec<u8>,
    state_label_paths: Vec<Vec<[f32; 2]>>,
    letter_length: f32,
    text_system: Option<vor_render::TextSystem>,
    /// Cache key for `text_system.prepare`: avoids re-shaping glyphon buffers
    /// when camera, viewport, and text layers have not changed.
    last_text_key: Option<(u32, u32, [u32; 3], u8, u8)>,

    /// Set when an edit needs a full mesh rebuild (the app recreates the GPU
    /// state while preserving camera/layers).
    reload_requested: bool,
    undo_requested: bool,
    redo_requested: bool,
    /// Animated trade markers (`#tradeAnimation`).
    trade_animator: TradeAnimator,
    /// Runtime-registered indices (lines + economy) for the FMG-ordered
    /// draw sequence.
    dyn_ids: vor_render::layers::DynamicLayerIds,
    /// Graticule labels (lat/long) drawn in world space when the coordinates
    /// layer is enabled.
    graticule_labels: Vec<GraticuleLabel>,
    /// Current graticule step in degrees (rebuilt on zoom like FMG
    /// `drawCoordinates`).
    coordinate_step: f32,
    /// Camera `extent_y` right after initial framing — reference for zoom
    /// scaling of text/graticule labels.
    fit_extent_y: f32,
    /// Declared LAST so `renderer` (which owns `wgpu::Surface`) and all GPU
    /// resources drop BEFORE the Wayland/X11 `Window` handle (prevents SIGSEGV on exit).
    window: Arc<Window>,
}

async fn init_state(window: Arc<Window>, cfg: ViewerConfig) -> State {
    let size = window.inner_size();
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());

    let surface = instance
        .create_surface(window.clone())
        .expect("create_surface");

    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        })
        .await
        .expect("no wgpu adapter compatible with surface");

    let adapter_info = adapter.get_info();
    info!(
        "wgpu adapter selected: {:?} {}",
        adapter_info.backend, adapter_info.name
    );

    let (device, queue) = adapter
        .request_device(
            &wgpu::DeviceDescriptor {
                label: Some("vor-device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                memory_hints: wgpu::MemoryHints::Performance,
            },
            None,
        )
        .await
        .expect("request_device");

    let caps = surface.get_capabilities(&adapter);
    let surface_format = caps
        .formats
        .iter()
        .copied()
        .find(|f| f.is_srgb())
        .unwrap_or(caps.formats[0]);

    let mut renderer = Renderer::new(
        surface,
        device,
        queue,
        (size.width, size.height),
        surface_format,
    );

    info!(
        "heightmap mesh: {} vertices, {} indices (bounds {:?} -> {:?})",
        cfg.mesh.vertices.len(),
        cfg.mesh.indices.len(),
        cfg.mesh.bounds_min,
        cfg.mesh.bounds_max
    );

    let mesh_bounds_min = cfg.mesh.bounds_min;
    let mesh_bounds_max = cfg.mesh.bounds_max;

    let world = cfg.world;

    // World bounds: the full world rectangle (Azgaar draws the sea filling the
    // world up to its edge; outside the world there is empty canvas, not more
    // ocean). The initial frame and the ocean quad both use these.
    let world_bounds_min = [0.0f32, 0.0f32];
    let world_bounds_max = [world.grid.width, world.grid.height];
    // FMG `#oceanBase` fill (default.json): #466eab, fully opaque.
    renderer.set_ocean(
        world_bounds_min,
        world_bounds_max,
        vor_render::biome::hex_color_to_linear("#466eab"),
    );

    // --- FMG `#ocean` group: bathymetry rings + tileable pattern ---
    let bathymetry_mesh = vor_render::ocean_layers::build_bathymetry_mesh(
        &world.grid,
        &vor_render::ocean_layers::DEFAULT_LIMITS,
    );
    info!(
        "ocean bathymetry: {}v/{}i",
        bathymetry_mesh.vertices.len(),
        bathymetry_mesh.indices.len()
    );
    // Registered later, after the fixed LAYER_* block (see below) so the
    // dynamic layers never shift the constants' `layers[idx-1]` mapping.

    let ocean_pattern_overlay = load_ocean_pattern(
        &renderer.device,
        &renderer.queue,
        renderer.format,
        renderer.msaa_count,
        world_bounds_min,
        world_bounds_max,
        renderer.camera_bind_layout(),
        "pattern1",
    );

    // --- Precompute water mask for the water gap & coast fill ---
    let is_water: Vec<bool> = {
        let n = world.pack.points_n();
        let mut w = Vec::with_capacity(n);
        for p in 0..n {
            let h = world.pack.cells.height.get(p).copied().unwrap_or(0);
            let fid = world.pack.cells.feature_id.get(p).copied().unwrap_or(0);
            let is_lake = world
                .pack
                .features
                .iter()
                .any(|f| f.id == fid as u32 && f.kind == vor_core::feature::FeatureType::Lake);
            w.push(h < 20 || is_lake);
        }
        w
    };

    // --- Heightmap color overlay (layer 1) ---
    // Azgaar parity: filled isoline bands per height level (not flat per-cell
    // colors). The ocean is excluded (`height < 20`), matching `data-render: 0`.
    // Base fill is the fractal landmass in the lowest land color (height 20)
    // so no white slivers appear between the 20-isoline and the fractal coast.
    let mut heightmap_color_mesh = vor_render::build_heightmap_band_mesh(&world.pack);
    let hm_base_color = vor_render::heightmap::height_color(20);
    let mut hm_base = cfg.mesh.clone();
    for v in &mut hm_base.vertices {
        v.color = hm_base_color;
    }
    prepend_coast_fill(&mut heightmap_color_mesh, &hm_base);
    info!(
        "heightmap color overlay: {}v/{}i",
        heightmap_color_mesh.vertices.len(),
        heightmap_color_mesh.indices.len()
    );
    info!(
        "is_water array: {} cells, {} water",
        world.pack.points_n(),
        is_water.iter().filter(|&&w| w).count()
    );

    // --- Mask source (layer 0, stencil) = fractal landmass ---
    // Keep `cfg.mesh` purely as the fractal landmass so raw Voronoi cell
    // edges never poke out in white beyond the fractal coastline stroke.
    renderer.set_mesh(&cfg.mesh);

    // --- Coastline strokes + drop shadow (FMG `#coastline`, always drawn) ---
    // Same fractal pipeline as the landmass fill: simplify → clipPoly →
    // fractalize → hybrid path, stroked with sea/lake island styles.
    let coastline_meshes = vor_render::build_coastline_meshes(
        &world.pack.vertices,
        &world.pack.features,
        world.grid.width,
        world.grid.height,
        &FractalSettings {
            seed: world.header.seed.parse::<u64>().unwrap_or(0),
            ..Default::default()
        },
        &vor_render::CoastlineStrokeSettings::default(),
    );
    info!(
        "coastline stroke: {}v/{}i, shadow: {}v/{}i",
        coastline_meshes.stroke.vertices.len(),
        coastline_meshes.stroke.indices.len(),
        coastline_meshes.shadow.vertices.len(),
        coastline_meshes.shadow.indices.len()
    );
    // Registered later, after the fixed LAYER_* block (see below).

    // --- Additional layers (draw order: bottom→top) ---

    // 1. Relief (FMG `#terrain`): Poisson-scattered symbol icons rendered
    // from the atlas overlay (drawn via `DrawItem::Relief`, not a mesh).
    let relief_icons = build_relief_instances(
        &world.pack,
        world.header.seed.parse::<u64>().unwrap_or(0),
        &ReliefSettings::default(),
    );
    info!("relief icons: {} instances", relief_icons.len());
    let relief_overlay = load_relief_atlas(
        &renderer.device,
        &renderer.queue,
        renderer.format,
        renderer.msaa_count,
        renderer.camera_bind_layout(),
        &relief_icons,
    );

    // 2. Biomes (landmass color)
    let biome_colors = biome_colors_from_catalog(&world.biomes);
    // FMG draws biomes with the getIsolines engine (one straight-ring polygon
    // set per biome id, evenodd) + a width-3 coastal gap stroke. Our coast_fill
    // anti-halo is kept prepended as a safety net (candidate for removal after
    // visual verification).
    let biome_isolines = build_biome_isolines_meshes(&world.pack, &biome_colors);
    let mut biome_mesh = biome_isolines.fill;
    // Coast fill: the fractal coastline protrudes beyond the outermost land
    // cells (fractal displacement), leaving a white halo where the mask covers
    // but the cell fill does not. Recolor the fractal landmass with the nearest
    // land cell's biome and prepend it, so the isoline fill paints on top.
    let coast_fill = build_biome_coast_fill(&cfg.mesh, &world.pack, &is_water, &biome_colors);
    if !coast_fill.indices.is_empty() {
        let shift = coast_fill.vertices.len() as u32;
        biome_mesh
            .vertices
            .splice(0..0, coast_fill.vertices.clone());
        biome_mesh.indices.splice(0..0, coast_fill.indices.clone());
        for idx in biome_mesh.indices.iter_mut().skip(coast_fill.indices.len()) {
            *idx += shift;
        }
        biome_mesh.bounds_min = coast_fill.bounds_min;
        biome_mesh.bounds_max = coast_fill.bounds_max;
        info!(
            "coast fill: {}v/{}i prepended to biomes mesh",
            coast_fill.vertices.len(),
            coast_fill.indices.len()
        );
    }
    info!(
        "biomes mesh (isolines + coast fill): {}v/{}i, gap {}v/{}i",
        biome_mesh.vertices.len(),
        biome_mesh.indices.len(),
        biome_isolines.gap.vertices.len(),
        biome_isolines.gap.indices.len()
    );

    // 3. Climate: temperature, precipitation, ice
    let temp_mesh = build_temperature_mesh(&world.grid);
    let temp_labels = vor_render::temperature::temperature_labels(&world.grid);
    info!(
        "temperature mesh: {}v/{}i",
        temp_mesh.vertices.len(),
        temp_mesh.indices.len()
    );
    // Temperature fills are semi-transparent (CSS `fill-opacity: 0.3`), so the
    // layer must be drawn with the alpha-blended pipeline to blend over biomes
    // instead of overwriting them. FMG masks it to land too (`mask: #land`),
    // so it registers masked + blended.

    let prec_mesh = build_precipitation_mesh(&world.grid);
    let wind_glyphs = vor_render::precipitation::wind_glyphs(
        &world.coordinates,
        &world.grid.points,
        world.grid.cells_x as usize,
        world.grid.cells_y as usize,
        world.grid.width,
        world.grid.height,
    );
    info!(
        "precipitation mesh: {}v/{}i",
        prec_mesh.vertices.len(),
        prec_mesh.indices.len()
    );

    let ice_meshes = build_ice_meshes(&world.ice);
    info!(
        "ice mesh: fill {}v/{}i, stroke {}v/{}i, shadow {}v/{}i",
        ice_meshes.fill.vertices.len(),
        ice_meshes.fill.indices.len(),
        ice_meshes.stroke.vertices.len(),
        ice_meshes.stroke.indices.len(),
        ice_meshes.shadow.vertices.len(),
        ice_meshes.shadow.indices.len()
    );

    // FMG `#routes`: tessellated strokes per subgroup (roads/trails/searoutes)
    // with exact dash patterns — replaces the old LineList approximation.
    let route_meshes = build_route_group_meshes(&world.routes);
    info!(
        "routes: roads {}v, trails {}v, searoutes {}v",
        route_meshes.roads.vertices.len(),
        route_meshes.trails.vertices.len(),
        route_meshes.searoutes.vertices.len()
    );

    // FMG `#goodsIcons` circles + `#goodsBurgs` plates (symbol quads go to the
    // atlas overlay; values to the glyphon text batch).
    let goods_circles_mesh = build_goods_icon_circles_mesh(&world.pack, &world.goods);
    let (goods_burgs_mesh, goods_plate_quads, goods_plate_labels) =
        build_goods_burg_plates(&world.burgs, &world.goods);
    let goods_quads = goods_icon_quads(&world.pack, &world.goods);
    info!(
        "goods: circles {}v, plates {}v, icon quads {}",
        goods_circles_mesh.vertices.len(),
        goods_burgs_mesh.vertices.len(),
        goods_quads.len() + goods_plate_quads.len()
    );
    let goods_overlay = load_goods_atlas(
        &renderer.device,
        &renderer.queue,
        renderer.format,
        renderer.msaa_count,
        renderer.camera_bind_layout(),
        &goods_quads,
    );
    let goods_plate_overlay = load_goods_atlas(
        &renderer.device,
        &renderer.queue,
        renderer.format,
        renderer.msaa_count,
        renderer.camera_bind_layout(),
        &goods_plate_quads,
    );

    // --- FMG Overlay group: markers, ruler measurers, compass rose ---
    let (marker_pins_mesh, _marker_labels) = build_marker_pins(&world.markers);
    let marker_emoji_font =
        std::fs::read(assets::asset_path("fonts/NotoEmoji-Regular.ttf")).unwrap_or_default();
    let marker_emoji_overlay =
        build_marker_emoji_mesh(&marker_emoji_font, &world.markers).map(|mesh| {
            StateLabelsOverlay::new(
                &renderer.device,
                &renderer.queue,
                renderer.format,
                &mesh,
                renderer.msaa_count,
                renderer.camera_bind_layout(),
            )
        });
    let ruler_layer = build_ruler_layer(&world.measurers, world.settings.distance_scale);
    let compass_overlay = load_compass_texture(
        &renderer.device,
        &renderer.queue,
        renderer.format,
        renderer.msaa_count,
        renderer.camera_bind_layout(),
    );
    let label_font_bytes =
        std::fs::read(assets::asset_path("fonts/AlmendraSC-Regular.ttf")).unwrap_or_default();
    let letter_length = measure_letter(&label_font_bytes, 22.0);
    let state_label_paths = compute_state_label_paths(&world.pack, &world.states, letter_length);

    // 4. Water: lakes, rivers
    let lake_meshes = build_lake_meshes(
        &world.pack,
        world.grid.width,
        world.grid.height,
        &FractalSettings {
            seed: world.header.seed.parse::<u64>().unwrap_or(0),
            ..Default::default()
        },
    );
    info!(
        "lake mesh: fill {}v/{}i, stroke {}v/{}i",
        lake_meshes.fill.vertices.len(),
        lake_meshes.fill.indices.len(),
        lake_meshes.stroke.vertices.len(),
        lake_meshes.stroke.indices.len()
    );

    let river_mesh = build_river_mesh(
        &world.pack.points,
        &world.pack.cells.flux,
        &world.rivers,
        world.settings.distance_scale,
        world.grid.width,
        world.grid.height,
    );
    info!(
        "rivers mesh: {}v/{}i",
        river_mesh.vertices.len(),
        river_mesh.indices.len()
    );

    // 5. Human geography fills: states, provinces, cultures, religions, population, zones
    // Each one carries its own water gap to keep colors from bleeding into the ocean.
    // States/provinces/cultures/religions use the common isoline engine
    // (`build_region_mesh` + `append_water_gap`), matching FMG `getIsolines`.

    let state_mesh = build_state_mesh(&world.pack.vertices, &world.pack, &world.states, &is_water);
    info!(
        "state fill + water gap: {}v/{}i",
        state_mesh.vertices.len(),
        state_mesh.indices.len()
    );

    let province_mesh = build_province_mesh(
        &world.pack.vertices,
        &world.pack,
        &world.provinces,
        &is_water,
    );
    info!(
        "province fill + water gap: {}v/{}i",
        province_mesh.vertices.len(),
        province_mesh.indices.len()
    );

    let culture_mesh = build_culture_mesh(
        &world.pack.vertices,
        &world.pack,
        &world.cultures,
        &is_water,
    );
    let culture_stroke_mesh = build_culture_stroke_mesh(&world.pack);
    info!(
        "culture fill + water gap: {}v/{}i",
        culture_mesh.vertices.len(),
        culture_mesh.indices.len()
    );

    let religion_mesh = build_religion_mesh(
        &world.pack.vertices,
        &world.pack,
        &world.religions,
        &is_water,
    );
    info!(
        "religion fill + water gap: {}v/{}i",
        religion_mesh.vertices.len(),
        religion_mesh.indices.len()
    );

    let population_mesh = build_population_bars_mesh(
        &world.pack.vertices,
        &world.pack,
        &world.burgs,
        1.0, // urbanization factor (Azgaar default `urbanization` = 1)
    );
    info!(
        "population bars: {}v/{}i",
        population_mesh.vertices.len(),
        population_mesh.indices.len()
    );

    let zone_mesh = build_zone_hatch_mesh(&world.pack, &world.zones);
    info!(
        "zones: {}v/{}i",
        zone_mesh.vertices.len(),
        zone_mesh.indices.len()
    );

    // 6. Borders & markers on top
    let border_state_mesh = build_border_mesh(&world.pack, BorderKind::State);
    let border_province_mesh = build_border_mesh(&world.pack, BorderKind::Province);
    let border_culture_mesh = build_border_mesh(&world.pack, BorderKind::Culture);
    info!(
        "borders (state/province/culture): {}v/{}i / {}v/{}i / {}v/{}i",
        border_state_mesh.vertices.len(),
        border_state_mesh.indices.len(),
        border_province_mesh.vertices.len(),
        border_province_mesh.indices.len(),
        border_culture_mesh.vertices.len(),
        border_culture_mesh.indices.len(),
    );

    // FMG v1.138: white per-group icons (not colored by state), blended.
    let burg_mesh = build_burg_icons_mesh(&world.burgs);
    info!(
        "burgs: {}v/{}i",
        burg_mesh.vertices.len(),
        burg_mesh.indices.len()
    );

    // --- Fixed layer block: registered EXACTLY in `LAYER_*` constant order ---
    // `Renderer::draw_layer(idx)` reads `self.layers[idx - 1]`, so THIS
    // registration order is the mapping between the `LayerFlags::LAYER_*`
    // constants (FMG `#viewbox` z-order) and the meshes. Reordering either
    // side without the other makes toggles activate the wrong layer — the
    // debug asserts below catch that in dev builds.
    let l_heightmap = renderer.add_layer_mesh(&heightmap_color_mesh); // #terrs
    assert_eq!(l_heightmap, vor_render::layers::LayerFlags::LAYER_HEIGHTMAP);
    let l_lakes = renderer.add_layer_mesh_blended(&lake_meshes.fill); // #lakes
    assert_eq!(l_lakes, vor_render::layers::LayerFlags::LAYER_LAKES);
    let l_biomes = renderer.add_layer_mesh_masked(&biome_mesh, false); // #biomes
    assert_eq!(l_biomes, vor_render::layers::LayerFlags::LAYER_BIOMES);
    // FMG `#rivers` carries `mask: url(#land)` (index.css) — the stencil of
    // the fractal landmass cuts each river exactly at the coastline.
    let l_rivers = renderer.add_layer_mesh_masked(&river_mesh, false); // #rivers
    assert_eq!(l_rivers, vor_render::layers::LayerFlags::LAYER_RIVERS);
    // Slot 5 (#terrain) stays occupied with an empty mesh so the LAYER_*
    // constants remain contiguous; the real relief drawing is the
    // `ReliefIconsOverlay` reached via `DrawItem::Relief`.
    let _relief_mesh = empty_heightmap_mesh();
    let l_relief = renderer.add_layer_mesh(&_relief_mesh); // #terrain
    assert_eq!(l_relief, vor_render::layers::LayerFlags::LAYER_RELIEF);
    let l_religion = renderer.add_layer_mesh_masked(&religion_mesh, true); // #relig
    assert_eq!(
        l_religion,
        vor_render::layers::LayerFlags::LAYER_RELIGION_FILL
    );
    let l_culture = renderer.add_layer_mesh_masked(&culture_mesh, true); // #cults
    assert_eq!(
        l_culture,
        vor_render::layers::LayerFlags::LAYER_CULTURE_FILL
    );
    let l_state = renderer.add_layer_mesh_masked(&state_mesh, true); // #regions
    assert_eq!(l_state, vor_render::layers::LayerFlags::LAYER_STATE_FILL);
    let l_province = renderer.add_layer_mesh_masked(&province_mesh, true); // #provs
    assert_eq!(
        l_province,
        vor_render::layers::LayerFlags::LAYER_PROVINCE_FILL
    );
    let l_zones = renderer.add_layer_mesh_blended(&zone_mesh); // #zones
    assert_eq!(l_zones, vor_render::layers::LayerFlags::LAYER_ZONES);
    let l_borders = renderer.add_layer_mesh_blended(&border_state_mesh); // #borders
    assert_eq!(
        l_borders,
        vor_render::layers::LayerFlags::LAYER_BORDER_STATE
    );
    let l_bprov = renderer.add_layer_mesh_blended(&border_province_mesh);
    assert_eq!(
        l_bprov,
        vor_render::layers::LayerFlags::LAYER_BORDER_PROVINCE
    );
    let l_bcult = renderer.add_layer_mesh_blended(&border_culture_mesh);
    assert_eq!(
        l_bcult,
        vor_render::layers::LayerFlags::LAYER_BORDER_CULTURE
    );
    // FMG `#temperature` has NO mask (index.css) — it paints over the ocean too.
    let l_temp = renderer.add_layer_mesh_blended(&temp_mesh); // #temperature
    assert_eq!(l_temp, vor_render::layers::LayerFlags::LAYER_TEMPERATURE);
    // FMG `#ice`: opacity 0.9 → alpha-blended; shadow/stroke are dynamic layers.
    let l_ice = renderer.add_layer_mesh_blended(&ice_meshes.fill); // #ice
    assert_eq!(l_ice, vor_render::layers::LayerFlags::LAYER_ICE);
    // FMG `#prec` has no mask by default (style-editor Clipping is optional).
    let l_prec = renderer.add_layer_mesh(&prec_mesh); // #prec
    assert_eq!(l_prec, vor_render::layers::LayerFlags::LAYER_PRECIPITATION);
    let l_population = renderer.add_layer_mesh_blended(&population_mesh); // #population
    assert_eq!(
        l_population,
        vor_render::layers::LayerFlags::LAYER_POPULATION
    );
    // FMG `#burgIcons` fill-opacity 0.7 → alpha-blended.
    let l_burgs = renderer.add_layer_mesh_blended(&burg_mesh); // #icons
    assert_eq!(l_burgs, vor_render::layers::LayerFlags::LAYER_BURGS);

    // --- Dynamic layers (indices captured in `dyn_ids`) ---
    // Registered AFTER the fixed block so `LAYER_*` ↔ `layers[idx-1]` stays
    // contiguous; their real indices travel inside `DynamicLayerIds`, so
    // position is free.
    let ocean_bathymetry_idx = renderer.add_layer_mesh_blended(&bathymetry_mesh);
    let layer_coastline_shadow_idx = renderer.add_layer_mesh_blended(&coastline_meshes.shadow);
    let layer_coastline_stroke_idx = renderer.add_layer_mesh_blended(&coastline_meshes.stroke);
    let layer_lake_stroke_idx = renderer.add_layer_mesh_blended(&lake_meshes.stroke);
    let layer_biome_gap_idx = renderer.add_layer_mesh_blended(&biome_isolines.gap);
    let layer_culture_stroke_idx = renderer.add_layer_mesh_blended(&culture_stroke_mesh);
    let layer_routes_roads_idx = renderer.add_layer_mesh_blended(&route_meshes.roads);
    let layer_routes_trails_idx = renderer.add_layer_mesh_blended(&route_meshes.trails);
    let layer_routes_searoutes_idx = renderer.add_layer_mesh_blended(&route_meshes.searoutes);
    let layer_ice_shadow_idx = renderer.add_layer_mesh_blended(&ice_meshes.shadow);
    let layer_ice_stroke_idx = renderer.add_layer_mesh_blended(&ice_meshes.stroke);
    let layer_goods_burgs_idx = renderer.add_layer_mesh_blended(&goods_burgs_mesh);
    let layer_marker_pins_idx = renderer.add_layer_mesh_blended(&marker_pins_mesh);
    let layer_ruler_under_idx = renderer.add_layer_mesh_blended(&ruler_layer.under);
    let layer_ruler_over_idx = renderer.add_layer_mesh_blended(&ruler_layer.over);
    let empty_lines_mesh = vor_render::HeightmapMesh {
        vertices: Vec::new(),
        indices: Vec::new(),
        bounds_min: [0.0; 2],
        bounds_max: [0.0; 2],
    };
    let layer_compass_lines_idx = renderer.add_line_layer(match &compass_overlay {
        Some(c) => &c.lines_mesh,
        None => &empty_lines_mesh,
    });

    // Extra economy layers (goods / markets / trade) are registered AFTER all
    // the fixed-constant layers (0..18) so `active_indices()` keeps matching.
    // They are drawn explicitly in the render loop via the indices stored here.

    // 6b. Goods (cells + icons) — FMG `#goods` sub-layers.
    let goods_cells_mesh = vor_render::goods::build_goods_cells_mesh(&world.pack, &world.goods);
    let layer_goods_cells_idx = renderer.add_layer_mesh_masked(&goods_cells_mesh, true);
    info!(
        "goods cells mesh: {}v/{}i (layer {})",
        goods_cells_mesh.vertices.len(),
        goods_cells_mesh.indices.len(),
        layer_goods_cells_idx
    );
    let goods_icons_mesh = vor_render::goods::build_goods_icons_mesh(&world.pack, &world.goods);
    let layer_goods_icons_idx = renderer.add_layer_mesh_masked(&goods_icons_mesh, false);
    info!(
        "goods icons mesh: {}v/{}i (layer {})",
        goods_icons_mesh.vertices.len(),
        goods_icons_mesh.indices.len(),
        layer_goods_icons_idx
    );

    // 6c. Markets (fill + border + center) — FMG `#markets`.
    let market_fill_mesh = vor_render::market::build_market_fill_mesh(&world.pack, &world.markets);
    let layer_market_fill_idx = renderer.add_layer_mesh_blended(&market_fill_mesh);
    let market_border_mesh =
        vor_render::market::build_market_border_mesh(&world.pack, &world.markets);
    let layer_market_border_idx = renderer.add_layer_mesh_blended(&market_border_mesh);
    let market_center_mesh =
        vor_render::market::build_market_center_mesh(&world.markets, &world.burgs);
    let layer_market_center_idx = renderer.add_layer_mesh(&market_center_mesh);
    info!(
        "markets mesh: fill {}v/{}i, border {}v/{}i, center {}v/{}i (layers {}/{}/{})",
        market_fill_mesh.vertices.len(),
        market_fill_mesh.indices.len(),
        market_border_mesh.vertices.len(),
        market_border_mesh.indices.len(),
        market_center_mesh.vertices.len(),
        market_center_mesh.indices.len(),
        layer_market_fill_idx,
        layer_market_border_idx,
        layer_market_center_idx
    );

    // 6d. Trade animation — FMG `#tradeAnimation`. The layer is created with a
    // fixed marker pool and its vertex buffer is rewritten every frame.
    const TRADE_MARKERS: usize = 30;
    let trade_mesh = TradeAnimator::empty_mesh(TRADE_MARKERS);
    let layer_trade_idx = renderer.add_layer_mesh_blended(&trade_mesh);
    let trade_animator = TradeAnimator::new(&world, TRADE_MARKERS);
    info!(
        "trade animation: {} batches, {} marker slots (layer {})",
        trade_animator.batch_count(),
        TRADE_MARKERS,
        layer_trade_idx
    );

    // --- Line layers (cells, grid, coordinates) ---
    let cells_mesh = build_cell_wireframe(&world.pack.vertices, world.pack.points_n());
    info!(
        "cells wireframe: {}v/{}i",
        cells_mesh.vertices.len(),
        cells_mesh.indices.len()
    );
    let line_cells_idx = renderer.add_line_layer(&cells_mesh);

    // FMG fills the grid pattern rect over the whole canvas
    // (max(mapWidth,graphWidth) × max(mapHeight,graphHeight)), not over the
    // landmass bounding box.
    let grid_mesh = build_grid_lines(world_bounds_min, world_bounds_max);
    info!(
        "grid lines: {}v/{}i",
        grid_mesh.vertices.len(),
        grid_mesh.indices.len()
    );
    let line_grid_idx = renderer.add_line_layer(&grid_mesh);

    // Initial step at scale = 1 (FMG: goal = lonT / scale / 10).
    let coordinate_step = vor_render::coordinates::pick_step(
        (world.coordinates.lon_r - world.coordinates.lon_l) / 10.0,
    );
    let coord_graticule = build_coordinate_graticule(
        &world.coordinates,
        world.grid.width,
        world.grid.height,
        coordinate_step,
    );
    info!(
        "coordinate graticule: {} lines ({:.0}° step), {} labels",
        coord_graticule.lines.vertices.len() / 2,
        coordinate_step,
        coord_graticule.labels.len()
    );
    let line_coordinates_idx = renderer.add_line_layer(&coord_graticule.lines);

    let mut camera = Camera::new([0.0, 0.0], 1000.0, size.width, size.height);
    camera.frame_bounds(world_bounds_min, world_bounds_max);

    let egui_ctx = egui::Context::default();
    ui::apply_voronia_theme(&egui_ctx);
    let pixels_per_point = window.scale_factor() as f32;
    let egui_winit = egui_winit::State::new(
        egui_ctx.clone(),
        egui::ViewportId::ROOT,
        window.as_ref(),
        Some(pixels_per_point),
        None,
        Some(renderer.device.limits().max_texture_dimension_2d as usize),
    );

    let egui_renderer = EguiRenderer::new(&renderer.device, surface_format, None, 1, false);

    let edit_buffer = EditBuffer::default();

    // Load default texture
    let texture_name = "marble-big".to_string();
    let texture_overlay = load_texture(
        &renderer.device,
        &renderer.queue,
        surface_format,
        renderer.msaa_count,
        world_bounds_min,
        world_bounds_max,
        renderer.camera_bind_layout(),
        &texture_name,
    );

    let text_system = {
        let ts = vor_render::TextSystem::new(
            &renderer.device,
            &renderer.queue,
            surface_format,
            (size.width, size.height),
            renderer.msaa_count,
        );
        info!("glyphon TextSystem initialized");
        Some(ts)
    };

    State {
        window,
        renderer,
        egui_ctx,
        egui_winit,
        egui_renderer,
        camera,
        mesh_bounds_min,
        mesh_bounds_max,
        map_path: cfg.map_path,
        cursor_screen: [0.0, 0.0],
        pan_active: false,
        pan_last: None,
        last_frame: Instant::now(),
        world,
        layer_flags: LayerFlags::default(),
        picked_cell: None,
        hover_cell: None,
        autosave_enabled: true,
        autosave_interval: 60.0,
        last_autosave: Instant::now(),
        has_unsaved_changes: false,
        edit_buffer,
        tool_state: ui::ToolState::default(),
        overviews: ui::OverviewsState::default(),
        emblem_cache: ui::EmblemTextureCache::new(),
        emblem_editor: ui::EmblemsEditorState::default(),
        dirty: false,
        dirty_flags: vor_render::layers::DirtyFlags::NONE,
        snapshot_requested: false,
        style_dirty: false,
        texture_name,
        texture_shift: [0.0, 0.0],
        heightmap_scheme: vor_render::heightmap::HeightmapScheme::Bright,
        heightmap_terracing: 0.0,
        heightmap_skip: 5,
        heightmap_relax: 0,
        heightmap_curved: true,
        grid_pattern: "pointyHex".to_string(),
        grid_scale: 1.0,
        grid_dx: 0.0,
        grid_dy: 0.0,
        relief_density: 0.4,
        relief_size: 1.0,
        relief_set: "simple".to_string(),
        biomes_opacity: 1.0,
        texture_overlay,
        ocean_pattern: ocean_pattern_overlay,
        relief_overlay,
        temp_labels,
        temp_unit: vor_render::temperature::TempUnit::C,
        wind_glyphs,
        goods_overlay,
        goods_plate_overlay,
        goods_plate_labels,
        marker_emoji_overlay,
        ruler_labels: ruler_layer.labels,
        compass_overlay,
        state_labels_overlay: None,
        state_labels_bucket: i32::MIN,
        label_font_bytes,
        state_label_paths,
        letter_length,
        text_system,
        last_text_key: None,
        reload_requested: false,
        undo_requested: false,
        redo_requested: false,
        trade_animator,
        dyn_ids: vor_render::layers::DynamicLayerIds {
            cells_line: line_cells_idx,
            grid_line: line_grid_idx,
            coordinates_line: line_coordinates_idx,

            goods_cells: layer_goods_cells_idx,
            goods_icons: layer_goods_icons_idx,
            market_fill: layer_market_fill_idx,
            market_border: layer_market_border_idx,
            market_center: layer_market_center_idx,
            trade: layer_trade_idx,
            coastline_shadow: layer_coastline_shadow_idx,
            coastline_stroke: layer_coastline_stroke_idx,
            ocean_bathymetry: ocean_bathymetry_idx,
            lake_stroke: layer_lake_stroke_idx,
            biome_gap: layer_biome_gap_idx,
            culture_stroke: layer_culture_stroke_idx,
            routes_roads: layer_routes_roads_idx,
            routes_trails: layer_routes_trails_idx,
            routes_searoutes: layer_routes_searoutes_idx,
            ice_shadow: layer_ice_shadow_idx,
            ice_stroke: layer_ice_stroke_idx,
            goods_burgs: layer_goods_burgs_idx,
            compass_lines: layer_compass_lines_idx,
            marker_pins: layer_marker_pins_idx,
            ruler_under: layer_ruler_under_idx,
            ruler_over: layer_ruler_over_idx,
        },
        graticule_labels: coord_graticule.labels,
        coordinate_step,
        fit_extent_y: camera.extent_y,
        active_tab: ui::TabId::Layers,
        show_export_modal: false,
        show_save_modal: false,
        show_load_modal: false,
        show_new_modal: false,
        show_welcome_modal: cfg.show_welcome,
        show_sidebar: true,
        map_viewport_px: [
            0.0,
            0.0,
            size.width.max(1) as f32,
            size.height.max(1) as f32,
        ],
        new_map_form: ui::NewMapForm::default(),
        pending_new_map: None,
        pending_load_path: None,
        load_path_input: String::new(),
        status_banner: None,
    }
}

impl State {
    /// Returns `(cursor_in_map_px, map_size_px)` relative to the unobstructed
    /// map viewport (excluding the top bar and left sidebar).
    fn map_cursor_and_size(&self) -> ([f32; 2], [f32; 2]) {
        let [vx, vy, vw, vh] = self.map_viewport_px;
        (
            [self.cursor_screen[0] - vx, self.cursor_screen[1] - vy],
            [vw.max(1.0), vh.max(1.0)],
        )
    }

    fn handle_window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        event: &WindowEvent,
    ) -> Result<(), AppError> {
        let _ = self.egui_winit.on_window_event(self.window.as_ref(), event);

        match event {
            WindowEvent::CloseRequested => {
                event_loop.exit();
            }
            WindowEvent::Resized(size) => {
                if size.width > 0 && size.height > 0 {
                    self.renderer.resize(size.width, size.height);
                    self.camera.set_viewport(size.width, size.height);
                    if let Some(ts) = &mut self.text_system {
                        ts.resize(&self.renderer.queue, size.width, size.height);
                    }
                    self.last_text_key = None;
                }
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                let size = self.window.inner_size();
                if size.width > 0 && size.height > 0 {
                    self.renderer.resize(size.width, size.height);
                    self.camera.set_viewport(size.width, size.height);
                    if let Some(ts) = &mut self.text_system {
                        ts.resize(&self.renderer.queue, size.width, size.height);
                    }
                    self.last_text_key = None;
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor_screen = [position.x as f32, position.y as f32];
                if self.pan_active {
                    if let Some(last) = self.pan_last {
                        let delta = [
                            self.cursor_screen[0] - last[0],
                            self.cursor_screen[1] - last[1],
                        ];
                        let (_, map_sz) = self.map_cursor_and_size();
                        self.camera.pan_by_screen_delta(delta, map_sz);
                    }
                    self.pan_last = Some(self.cursor_screen);
                } else {
                    let (mc, map_sz) = self.map_cursor_and_size();
                    let world = self.camera.screen_to_world(mc, map_sz);
                    self.hover_cell = pick_cell(world, &self.world.pack.points);
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let shift_held = self.egui_ctx.input(|i| i.modifiers.shift);
                if *button == MouseButton::Left
                    && *state == ElementState::Pressed
                    && shift_held
                    && self.tool_state.brush_mode != ui::BrushMode::None
                {
                    let (mc, map_sz) = self.map_cursor_and_size();
                    let world_pos = self.camera.screen_to_world(mc, map_sz);
                    if let Some(cid) = pick_cell(world_pos, &self.world.pack.points) {
                        let changed = match self.tool_state.brush_mode {
                            ui::BrushMode::None => 0,
                            ui::BrushMode::RaiseTerrain => vor_edit::paint_heightmap(
                                &mut self.world,
                                cid,
                                self.tool_state.brush_radius,
                                self.tool_state.brush_power,
                            ),
                            ui::BrushMode::LowerTerrain => vor_edit::paint_heightmap(
                                &mut self.world,
                                cid,
                                self.tool_state.brush_radius,
                                -self.tool_state.brush_power,
                            ),
                            ui::BrushMode::SmoothTerrain => vor_edit::smooth_heightmap(
                                &mut self.world,
                                cid,
                                self.tool_state.brush_radius,
                                0.5,
                            ),
                            ui::BrushMode::FlattenTerrain => vor_edit::flatten_heightmap(
                                &mut self.world,
                                cid,
                                self.tool_state.brush_radius,
                                self.tool_state.flatten_target,
                                0.7,
                            ),
                            ui::BrushMode::PaintStateBorder => vor_edit::paint_state_border(
                                &mut self.world,
                                cid,
                                self.tool_state.brush_radius,
                                self.tool_state.target_state_id,
                            ),
                            ui::BrushMode::PaintCulture => vor_edit::paint_culture(
                                &mut self.world,
                                cid,
                                self.tool_state.brush_radius,
                                self.tool_state.target_culture_id,
                            ),
                            ui::BrushMode::PaintReligion => vor_edit::paint_religion(
                                &mut self.world,
                                cid,
                                self.tool_state.brush_radius,
                                self.tool_state.target_religion_id,
                            ),
                            ui::BrushMode::PaintProvince => vor_edit::paint_province(
                                &mut self.world,
                                cid,
                                self.tool_state.brush_radius,
                                self.tool_state.target_province_id,
                            ),
                            ui::BrushMode::PaintBiome => vor_edit::paint_biome(
                                &mut self.world,
                                cid,
                                self.tool_state.brush_radius,
                                self.tool_state.target_biome_id,
                            ),
                            ui::BrushMode::PaintZone => vor_edit::paint_zone(
                                &mut self.world,
                                cid,
                                self.tool_state.brush_radius,
                                self.tool_state.target_zone_id,
                            ),
                            ui::BrushMode::CreateRiver
                            | ui::BrushMode::CreateRoute
                            | ui::BrushMode::Ruler => {
                                self.tool_state.draft_cells.push(cid as u32);
                                self.tool_state.draft_points.push(world_pos);
                                0
                            }
                        };
                        if changed > 0 {
                            use vor_render::layers::DirtyFlags;
                            let flag = match self.tool_state.brush_mode {
                                ui::BrushMode::RaiseTerrain
                                | ui::BrushMode::LowerTerrain
                                | ui::BrushMode::SmoothTerrain
                                | ui::BrushMode::FlattenTerrain => DirtyFlags::HEIGHTMAP,
                                ui::BrushMode::PaintStateBorder => DirtyFlags::STATES,
                                ui::BrushMode::PaintCulture => DirtyFlags::CULTURES,
                                ui::BrushMode::PaintReligion => DirtyFlags::RELIGIONS,
                                ui::BrushMode::PaintProvince => DirtyFlags::PROVINCES,
                                ui::BrushMode::PaintBiome => DirtyFlags::BIOMES,
                                ui::BrushMode::PaintZone => DirtyFlags::ZONES,
                                _ => DirtyFlags::FULL_RELOAD,
                            };
                            if flag == DirtyFlags::FULL_RELOAD {
                                self.dirty = true;
                            } else {
                                self.dirty_flags.insert(flag);
                                self.snapshot_requested = true;
                            }
                        }
                    }
                } else if *button == MouseButton::Left {
                    self.pan_active = *state == ElementState::Pressed;
                    if self.pan_active {
                        self.pan_last = Some(self.cursor_screen);
                    } else {
                        self.pan_last = None;
                    }
                }
                if *button == MouseButton::Right && *state == ElementState::Pressed {
                    let (mc, map_sz) = self.map_cursor_and_size();
                    let world = self.camera.screen_to_world(mc, map_sz);
                    if self.layer_flags.trade {
                        let pick_r = (self.camera.extent_y * 0.025).max(8.0);
                        if let Some(info) = self.trade_animator.pick_marker(world, pick_r) {
                            self.overviews.selected_trade = Some(info);
                        }
                    }
                    self.picked_cell = pick_cell(world, &self.world.pack.points);
                    self.edit_buffer.selected_entity_id = None;
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let pixels = match delta {
                    MouseScrollDelta::LineDelta(_, y) => -y * 50.0,
                    MouseScrollDelta::PixelDelta(d) => -(d.y as f32),
                };
                let factor = (1.001_f32).powf(pixels);
                let (mc, map_sz) = self.map_cursor_and_size();
                self.camera.zoom_at_cursor(mc, map_sz, factor);
            }
            WindowEvent::RedrawRequested => {
                self.redraw()?;
            }
            _ => {}
        }
        Ok(())
    }

    fn redraw(&mut self) -> Result<(), AppError> {
        self.window.request_redraw();

        // ---- Camera uniform ----
        let uniform = self.camera.uniform();
        self.renderer.queue.write_buffer(
            &self.renderer.camera_buf,
            0,
            bytemuck::cast_slice(&[uniform]),
        );

        // ---- Egui frame ----
        let raw_input = self.egui_winit.take_egui_input(self.window.as_ref());
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f32();
        self.last_frame = now;
        let fps = if dt > 0.0 { 1.0 / dt } else { 0.0 };

        if self.layer_flags.trade {
            let vertices = self.trade_animator.update(dt);
            self.renderer
                .write_layer_vertices(self.dyn_ids.trade, &vertices);
        }

        // Keep swapchain, MSAA, camera aspect, and text viewport strictly in
        // sync with `window.inner_size()` (prevents Wayland maximize/HiDPI desync).
        let win_px = self.window.inner_size();
        if win_px.width > 0
            && win_px.height > 0
            && (win_px.width != self.renderer.surface_config.width
                || win_px.height != self.renderer.surface_config.height)
        {
            self.renderer.resize(win_px.width, win_px.height);
            self.camera.set_viewport(win_px.width, win_px.height);
            if let Some(ts) = &mut self.text_system {
                ts.resize(&self.renderer.queue, win_px.width, win_px.height);
            }
            self.last_text_key = None;
        }

        let map_path = self.map_path.clone();
        let (mc_px, map_sz_px) = self.map_cursor_and_size();
        let world_cursor = self.camera.screen_to_world(mc_px, map_sz_px);
        let picked_cell = self.picked_cell;

        // FMG `scale` relative to the initial fit: >1 zoomed in, <1 out.
        let zoom_scale = self.fit_extent_y / self.camera.extent_y.max(1.0);

        // drawCoordinates redraws on every pan/zoom with
        // `goal = lonT / scale / 10`; we rebuild when the picked step changes.
        if self.layer_flags.coordinates {
            let goal = (self.world.coordinates.lon_r - self.world.coordinates.lon_l)
                / zoom_scale.max(1e-6)
                / 10.0;
            let new_step = vor_render::coordinates::pick_step(goal);
            if new_step != self.coordinate_step {
                let grat = build_coordinate_graticule(
                    &self.world.coordinates,
                    self.world.grid.width,
                    self.world.grid.height,
                    new_step,
                );
                self.renderer
                    .update_line_layer(self.dyn_ids.coordinates_line, &grat.lines);
                self.graticule_labels = grat.labels;
                self.coordinate_step = new_step;
            }
        }

        // Rebuild state-label mesh when the zoom bucket changes (FMG rescales
        // label fonts on zoom; we quantize into buckets).
        if self.layer_flags.labels {
            let bucket = ((zoom_scale * 8.0).round() as i32).max(0);
            if bucket != self.state_labels_bucket {
                self.state_labels_bucket = bucket;
                let font_world =
                    ((22.0 + 22.0 / zoom_scale.max(1e-6)) / 2.0 * 100.0).round() / 100.0;
                let names: Vec<String> = self
                    .state_label_paths
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p.len() >= 2)
                    .filter_map(|(i, _)| self.world.states.get(i).map(|st| st.name.clone()))
                    .collect();
                let strips = rasterize_strips(&self.label_font_bytes, &names, 64.0);
                let mesh = build_label_mesh(
                    &strips,
                    &self.state_label_paths,
                    &self.world.states,
                    font_world,
                    self.letter_length,
                );
                self.state_labels_overlay = Some(StateLabelsOverlay::new(
                    &self.renderer.device,
                    &self.renderer.queue,
                    self.renderer.format,
                    &mesh,
                    self.renderer.msaa_count,
                    self.renderer.camera_bind_layout(),
                ));
            }
        }

        let world = &mut self.world;

        let distance_scale = world.settings.distance_scale;

        let vorn_save_path = self.map_path.with_extension("vorn");

        // Cell tooltip (Azgaar-style): show info about the cell under the cursor.
        // Built here (outside the egui closure) and rendered with the debug painter.
        let hover_text: Option<String> = self.hover_cell.map(|cid| {
            let h = world.pack.cells.height.get(cid).copied().unwrap_or(0);
            let height_m = world.settings.height_m(h);
            let bi = world.pack.cells.biome.get(cid).copied().unwrap_or(0);
            let biome = world
                .biomes
                .get(bi as usize)
                .map(|b| b.name.as_str())
                .unwrap_or("?");
            let mut parts = vec![
                format!("Cell #{cid}"),
                format!("{height_m:.0}{}", world.settings.height_unit),
                biome.to_string(),
            ];
            let sid = world.pack.cells.state.get(cid).copied().unwrap_or(0);
            if sid > 0 {
                if let Some(s) = world.states.iter().find(|s| s.id == sid && !s.removed) {
                    parts.push(s.name.clone());
                }
            }
            let bid = world.pack.cells.burg.get(cid).copied().unwrap_or(0);
            if bid > 0 {
                if let Some(b) = world.burgs.iter().find(|b| b.id == bid && !b.removed) {
                    parts.push(format!("Burg: {}", b.name));
                }
            }
            let rid = world.pack.cells.river.get(cid).copied().unwrap_or(0);
            if rid > 0 {
                if let Some(r) = world.rivers.iter().find(|r| r.id == rid) {
                    if !r.name.is_empty() {
                        parts.push(format!("River: {}", r.name));
                    }
                }
            }
            parts.join("  ·  ")
        });

        // Destructure mutable refs to pass into the FnOnce closure
        let last_texture = self.texture_name.clone();
        let texture_name = &mut self.texture_name;
        let texture_shift = &mut self.texture_shift;
        let temp_unit = &mut self.temp_unit;
        let heightmap_scheme = &mut self.heightmap_scheme;
        let heightmap_terracing = &mut self.heightmap_terracing;
        let heightmap_skip = &mut self.heightmap_skip;
        let heightmap_relax = &mut self.heightmap_relax;
        let heightmap_curved = &mut self.heightmap_curved;
        let grid_pattern = &mut self.grid_pattern;
        let grid_scale = &mut self.grid_scale;
        let grid_dx = &mut self.grid_dx;
        let grid_dy = &mut self.grid_dy;
        let relief_density = &mut self.relief_density;
        let relief_size = &mut self.relief_size;
        let relief_set = &mut self.relief_set;
        let biomes_opacity = &mut self.biomes_opacity;
        let style_dirty = &mut self.style_dirty;
        let _texture_overlay = &mut self.texture_overlay;
        let active_tab = &mut self.active_tab;
        let layer_flags = &mut self.layer_flags;
        let edit_buffer = &mut self.edit_buffer;
        let tool_state = &mut self.tool_state;
        let overviews = &mut self.overviews;
        let emblem_cache = &mut self.emblem_cache;
        let emblem_editor = &mut self.emblem_editor;
        let dirty = &mut self.dirty;
        let dirty_flags = &mut self.dirty_flags;
        let show_export = &mut self.show_export_modal;
        let show_save = &mut self.show_save_modal;
        let show_load = &mut self.show_load_modal;
        let show_new = &mut self.show_new_modal;
        let show_welcome = &mut self.show_welcome_modal;
        let show_sidebar = &mut self.show_sidebar;
        let new_map_form = &mut self.new_map_form;
        let pending_new_map = &mut self.pending_new_map;
        let pending_load_path = &mut self.pending_load_path;
        let load_path_input = &mut self.load_path_input;
        let status_banner = &mut self.status_banner;
        let map_path_mut = &mut self.map_path;
        let undo_requested = &mut self.undo_requested;
        let redo_requested = &mut self.redo_requested;
        let autosave_enabled = &mut self.autosave_enabled;
        let camera = &mut self.camera;
        let renderer = &self.renderer;
        let dyn_ids = &self.dyn_ids;
        let mesh_bounds_min = self.mesh_bounds_min;
        let mesh_bounds_max = self.mesh_bounds_max;
        let export_texture_overlay = &self.texture_overlay;
        let export_relief_overlay = &self.relief_overlay;
        let export_goods_overlay = &self.goods_overlay;
        let export_compass_overlay = &self.compass_overlay;
        let export_marker_emoji_overlay = &self.marker_emoji_overlay;
        let export_state_labels_overlay = &self.state_labels_overlay;
        let export_texture_shift = *texture_shift;

        let cursor_screen = self.cursor_screen;
        let mut map_rect_logical = [0.0_f32, 0.0, 1.0, 1.0];
        let output = self.egui_ctx.run(raw_input, |ctx| {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::Z)) {
                *undo_requested = true;
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::Y)) {
                *redo_requested = true;
            }

            // FMG-style keyboard shortcuts when not typing in a text input
            if !ctx.wants_keyboard_input() {
                if ctx.input(|i| {
                    i.key_pressed(egui::Key::Num0)
                        || i.key_pressed(egui::Key::Home)
                        || i.key_pressed(egui::Key::F)
                }) {
                    camera.frame_bounds(mesh_bounds_min, mesh_bounds_max);
                }
                if ctx.input(|i| i.key_pressed(egui::Key::M)) {
                    overviews.show_minimap = !overviews.show_minimap;
                }
                if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                    tool_state.brush_mode = ui::BrushMode::None;
                    *show_export = false;
                    *show_save = false;
                    *show_load = false;
                    *show_new = false;
                }
                let pan_step = camera.extent_y * 0.08;
                if ctx.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
                    camera.center[1] -= pan_step;
                }
                if ctx.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
                    camera.center[1] += pan_step;
                }
                if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                    camera.center[0] -= pan_step;
                }
                if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                    camera.center[0] += pan_step;
                }
                if ctx.input(|i| i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals))
                {
                    camera.extent_y = (camera.extent_y * 0.8).max(10.0);
                }
                if ctx.input(|i| i.key_pressed(egui::Key::Minus)) {
                    camera.extent_y = (camera.extent_y * 1.25).min(5000.0);
                }
            }

            // Live brush radius cursor circle or draft polyline for River/Route/Ruler
            if matches!(
                tool_state.brush_mode,
                ui::BrushMode::CreateRiver | ui::BrushMode::CreateRoute | ui::BrushMode::Ruler
            ) {
                if tool_state.draft_points.len() >= 2 {
                    let col = match tool_state.brush_mode {
                        ui::BrushMode::CreateRiver => egui::Color32::from_rgb(93, 151, 187),
                        ui::BrushMode::CreateRoute => egui::Color32::from_rgb(240, 180, 60),
                        _ => egui::Color32::WHITE,
                    };
                    let logical_size = [ctx.screen_rect().width(), ctx.screen_rect().height()];
                    let screen_pts: Vec<egui::Pos2> = tool_state
                        .draft_points
                        .iter()
                        .map(|&p| {
                            let s = camera.world_to_screen(p, logical_size);
                            egui::pos2(s[0], s[1])
                        })
                        .collect();
                    ctx.debug_painter().add(egui::Shape::line(
                        screen_pts,
                        egui::Stroke::new(2.5_f32, col),
                    ));
                }
            } else if tool_state.brush_mode != ui::BrushMode::None {
                let logical_h = ctx.screen_rect().height().max(1.0);
                let ppp = ctx.pixels_per_point().max(1e-3);
                let px_per_world = logical_h / camera.extent_y.max(1.0);
                let r_screen = (tool_state.brush_radius * px_per_world).max(4.0);
                let stroke_col = match tool_state.brush_mode {
                    ui::BrushMode::RaiseTerrain => egui::Color32::from_rgb(80, 220, 120),
                    ui::BrushMode::LowerTerrain => egui::Color32::from_rgb(235, 95, 95),
                    ui::BrushMode::SmoothTerrain => egui::Color32::from_rgb(80, 200, 240),
                    ui::BrushMode::FlattenTerrain => egui::Color32::from_rgb(245, 195, 70),
                    ui::BrushMode::PaintStateBorder => egui::Color32::from_rgb(220, 110, 245),
                    ui::BrushMode::PaintCulture => egui::Color32::from_rgb(255, 160, 80),
                    ui::BrushMode::PaintReligion => egui::Color32::from_rgb(255, 220, 100),
                    ui::BrushMode::PaintProvince => egui::Color32::from_rgb(130, 180, 255),
                    ui::BrushMode::PaintBiome => egui::Color32::from_rgb(110, 225, 140),
                    ui::BrushMode::PaintZone => egui::Color32::from_rgb(100, 230, 190),
                    _ => egui::Color32::TRANSPARENT,
                };
                ctx.debug_painter().circle_stroke(
                    egui::pos2(cursor_screen[0] / ppp, cursor_screen[1] / ppp),
                    r_screen,
                    egui::Stroke::new(1.5_f32, stroke_col),
                );
            }

            // Cell tooltip (Azgaar-style): dynamically sized pill at bottom center.
            if let Some(text) = &hover_text {
                let painter = ctx.debug_painter();
                let logical_w = ctx.screen_rect().width();
                let logical_h = ctx.screen_rect().height();
                let w =
                    (text.len() as f32 * 6.8 + 24.0).clamp(240.0, (logical_w - 280.0).max(240.0));
                let h = 24.0;
                let x = (logical_w - w) * 0.5;
                let y = logical_h - 44.0;
                let rect = egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h));
                painter.rect_filled(
                    rect,
                    4.0,
                    egui::Color32::from_rgba_unmultiplied(20, 22, 26, 220),
                );
                painter.text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    text,
                    egui::FontId::proportional(13.0),
                    egui::Color32::from_rgb(240, 240, 240),
                );
            }

            // Top workbench command bar
            let map_label = map_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("Untitled");
            egui::TopBottomPanel::top("vor-title").show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.toggle_value(show_sidebar, "Panel");
                    ui.separator();
                    ui.strong("Voronia");
                    ui.label(map_label);
                    ui.separator();
                    if ui.button("New").clicked() {
                        *show_new = true;
                    }
                    if ui.button("Open").clicked() {
                        *show_load = true;
                    }
                    if ui.button("Save").clicked() {
                        *show_save = true;
                    }
                    if ui.button("Export").clicked() {
                        *show_export = true;
                    }
                    ui.separator();
                    if ui.button("Undo").clicked() {
                        *undo_requested = true;
                    }
                    if ui.button("Redo").clicked() {
                        *redo_requested = true;
                    }
                    if ui.button("Fit").clicked() {
                        camera.frame_bounds(mesh_bounds_min, mesh_bounds_max);
                    }
                    ui.toggle_value(&mut overviews.show_minimap, "Minimap");

                    if let Some((msg, is_err)) = status_banner.clone() {
                        ui.separator();
                        let col = if is_err {
                            egui::Color32::from_rgb(0xe0, 0x70, 0x5c)
                        } else {
                            egui::Color32::from_rgb(0x7d, 0xc9, 0x9b)
                        };
                        ui.label(egui::RichText::new(msg).small().color(col));
                        if ui.small_button("x").clicked() {
                            *status_banner = None;
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.small(format!("{fps:.0} fps"));
                        ui.separator();
                        ui.small(format!("({:.0}, {:.0})", world_cursor[0], world_cursor[1]));
                    });
                });
            });

            // Collapsible & resizable left inspector drawer
            if *show_sidebar {
                egui::SidePanel::left("vor-panel")
                    .resizable(true)
                    .default_width(PANEL_WIDTH)
                    .width_range(268.0..=390.0)
                    .show(ctx, |ui| {
                        ui.horizontal(|ui| {
                            for tab in &ui::TabId::ALL {
                                let selected = *active_tab == *tab;
                                if ui.selectable_label(selected, tab.label()).clicked() {
                                    *active_tab = *tab;
                                }
                            }
                        });
                        ui.separator();

                        egui::ScrollArea::vertical().show(ui, |ui| match *active_tab {
                            ui::TabId::Layers => ui::layers_tab(ui, layer_flags),
                            ui::TabId::Info => ui::info_tab(
                                ui,
                                picked_cell,
                                world,
                                edit_buffer,
                                dirty,
                                emblem_cache,
                                emblem_editor,
                            ),
                            ui::TabId::Tools => ui::tools_tab(
                                ui,
                                ui::ToolsContext {
                                    world,
                                    dirty,
                                    tool_state,
                                    overviews,
                                    show_emblems_editor: &mut emblem_editor.open,
                                    picked_cell,
                                },
                            ),
                            ui::TabId::Options => {
                                ui::options_tab(ui, world, dirty, &mut overviews.show_world_config)
                            }
                            ui::TabId::Style => ui::style_tab(
                                ui,
                                crate::ui::style::StyleState {
                                    texture_name,
                                    texture_shift,
                                    temp_unit,
                                    heightmap_scheme,
                                    heightmap_terracing,
                                    heightmap_skip,
                                    heightmap_relax,
                                    heightmap_curved,
                                    grid_pattern,
                                    grid_scale,
                                    grid_dx,
                                    grid_dy,
                                    relief_density,
                                    relief_size,
                                    relief_set,
                                    biomes_opacity,
                                    dirty: style_dirty,
                                },
                            ),
                            ui::TabId::About => ui::about_tab(ui),
                        });
                    });
            }

            // Capture the unobstructed map area (right of sidebar, below top bar)
            // so Pass 1 renders strictly inside it without being covered by panels.
            let avail = ctx.available_rect();
            map_rect_logical = [
                avail.min.x.max(0.0),
                avail.min.y.max(0.0),
                avail.width().max(1.0),
                avail.height().max(1.0),
            ];

            ui::draw_emblems_overlay(
                ctx,
                world,
                camera,
                map_rect_logical,
                layer_flags,
                emblem_cache,
            );
            if layer_flags.military {
                ui::draw_military_overlay(ctx, world, camera, map_rect_logical);
            }

            // --- Floating FMG Overview Windows ---
            let mut oc = ui::OverviewsContext {
                world,
                state: overviews,
                camera,
                edit_buffer,
                active_tab,
                dirty,
            };
            ui::overviews_windows(
                ctx,
                ui::OverviewsContext {
                    world: oc.world,
                    state: oc.state,
                    camera: oc.camera,
                    edit_buffer: oc.edit_buffer,
                    active_tab: oc.active_tab,
                    dirty: oc.dirty,
                },
            );
            ui::show_world_tools_windows(ctx, &mut oc, tool_state, picked_cell);
            ui::show_emblems_editor_window(
                ctx,
                world,
                emblem_editor,
                emblem_cache,
                dirty,
                dirty_flags,
            );

            // --- Modals (outside sidebar, centered) ---
            if *show_export {
                let overlays = crate::png_export::ExportOverlays {
                    texture: export_texture_overlay.as_ref(),
                    texture_shift: export_texture_shift,
                    relief: export_relief_overlay.as_ref(),
                    goods_icons: export_goods_overlay.as_ref(),
                    compass: export_compass_overlay.as_ref(),
                    marker_emoji: export_marker_emoji_overlay.as_ref(),
                    state_labels: export_state_labels_overlay.as_ref(),
                };
                ui::export_modal(
                    ctx,
                    show_export,
                    renderer,
                    camera,
                    layer_flags,
                    dyn_ids,
                    &overlays,
                    &vorn_save_path,
                    world,
                );
            }
            if *show_save {
                if let Some(new_path) =
                    ui::save_modal(ctx, show_save, world, &vorn_save_path, autosave_enabled)
                {
                    *map_path_mut = new_path;
                }
            }
            if *show_load {
                if let Some(path) = ui::load_modal(ctx, show_load, load_path_input, status_banner) {
                    *status_banner = Some((format!("Loading {}…", path.display()), false));
                    *pending_load_path = Some(path);
                }
            }
            if *show_new {
                if let Some(request) = ui::new_map_modal(ctx, show_new, new_map_form) {
                    *pending_new_map = Some(request);
                }
            }
            if let Some(welcome_action) = ui::welcome_modal(ctx, show_welcome) {
                match welcome_action {
                    ui::WelcomeAction::OpenFile(path) => *pending_load_path = Some(path),
                    ui::WelcomeAction::OpenNewMapDialog => *show_new = true,
                    ui::WelcomeAction::GenerateTemplate(template) => {
                        *pending_new_map = Some(worldgen::NewMapRequest {
                            seed: String::new(),
                            width: 1000,
                            height: 700,
                            cells: 8000,
                            template,
                        });
                    }
                    ui::WelcomeAction::ExploreCurrent => {}
                }
            }

            // FMG `#scaleBar` (screen-space, logical px): white top line w2,
            // dark bottom line offset +2, dark ticks at each fifth, 6 labels ABOVE.
            if layer_flags.scale_bar {
                let logical_w = ctx.screen_rect().width();
                let logical_h = ctx.screen_rect().height();
                let (bar_w, sub_km) = vor_render::scale_bar::scale_bar_geometry(
                    logical_h,
                    camera.extent_y,
                    distance_scale,
                );
                let painter = ctx.debug_painter();
                let size = 2.0_f32;
                let x0 = logical_w - 30.0 - bar_w;
                let y0 = logical_h - 40.0;
                let white = egui::Color32::WHITE;
                let dark = egui::Color32::from_rgb(0x3d, 0x3d, 0x3d);
                painter.line_segment(
                    [
                        egui::pos2(x0, y0 + size),
                        egui::pos2(x0 + bar_w + size, y0 + size),
                    ],
                    egui::Stroke::new(size, dark),
                );
                painter.line_segment(
                    [
                        egui::pos2(x0 + 0.5, y0),
                        egui::pos2(x0 + bar_w + size - 0.5, y0),
                    ],
                    egui::Stroke::new(size, white),
                );
                for i in 0..=5 {
                    let tx = x0 + bar_w * i as f32 / 5.0;
                    painter.line_segment(
                        [egui::pos2(tx, y0 - size), egui::pos2(tx + size, y0 + size)],
                        egui::Stroke::new(size * 3.0, dark),
                    );
                }
                for i in 0..=5 {
                    let value = sub_km * i as f32;
                    let label = if i == 5 {
                        format!("{:.0} km", value)
                    } else {
                        format!("{:.0}", value)
                    };
                    painter.text(
                        egui::pos2(x0 + bar_w * i as f32 / 5.0, y0 - 10.0),
                        egui::Align2::CENTER_CENTER,
                        label,
                        egui::FontId::proportional(10.0),
                        white,
                    );
                }
            }
        });

        // Style rebuilds run OUTSIDE the egui closure: the closure already
        // holds disjoint `&mut` borrows of `self.*` fields, so any direct
        // `self.xxx` access inside it conflicts (E0500/E0502). The Style tab
        // sets `self.style_dirty = true` via the borrowed `style_dirty` ref;
        // we pick it up here once the closure (and those borrows) is done.
        if self.style_dirty {
            // Heightmap rebuild (scheme/skip/relax/terracing/curve)
            {
                use vor_render::isoline::{build_heightmap_band_mesh_with, HeightmapBandOptions};
                let opts = HeightmapBandOptions {
                    scheme: self.heightmap_scheme,
                    skip: self.heightmap_skip,
                    relax: self.heightmap_relax,
                    terracing: self.heightmap_terracing,
                    curved: self.heightmap_curved,
                };
                let new_mesh = build_heightmap_band_mesh_with(&world.pack, &opts);
                self.renderer
                    .update_layer(vor_render::layers::LayerFlags::LAYER_HEIGHTMAP, &new_mesh);
            }
            // Grid rebuild — pattern/scale/dx/dy handling deferred to grid.rs refactor;
            // for now rebuild with world bounds to demonstrate dirty tracking.
            {
                let grid_mesh = vor_render::grid::build_grid_lines(
                    [0.0, 0.0],
                    [world.grid.width, world.grid.height],
                );
                self.renderer
                    .update_line_layer(self.dyn_ids.grid_line, &grid_mesh);
            }
            // Relief rebuild (density/size/set) — reuses init logic
            {
                let relief_icons = vor_render::relief::build_relief_instances(
                    &world.pack,
                    world.header.seed.parse::<u64>().unwrap_or(0),
                    &vor_render::relief::ReliefSettings {
                        density: self.relief_density,
                        size: self.relief_size,
                    },
                );
                // For set selection, reload atlas if needed (simple uses same atlas for now)
                if let Some(overlay) = load_relief_atlas(
                    &self.renderer.device,
                    &self.renderer.queue,
                    self.renderer.format,
                    self.renderer.msaa_count,
                    self.renderer.camera_bind_layout(),
                    &relief_icons,
                ) {
                    self.relief_overlay = Some(overlay);
                }
            }
            self.style_dirty = false;
            tracing::info!("style rebuilt: heightmap/grid/relief");
        }

        // Upload textures (font atlas etc.) — without this egui draws nothing.
        for (tex_id, img_delta) in &output.textures_delta.set {
            self.egui_renderer.update_texture(
                &self.renderer.device,
                &self.renderer.queue,
                *tex_id,
                img_delta,
            );
        }
        for tex_id in &output.textures_delta.free {
            self.egui_renderer.free_texture(tex_id);
        }

        let clipped = self
            .egui_ctx
            .tessellate(output.shapes, self.window.scale_factor() as f32);
        self.egui_winit
            .handle_platform_output(self.window.as_ref(), output.platform_output);

        let screen_size_px = self.window.inner_size();
        let pixels_per_point = self.window.scale_factor() as f32;
        let screen_descriptor = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [screen_size_px.width, screen_size_px.height],
            pixels_per_point,
        };

        // Sync unobstructed map viewport (physical px) and camera aspect/cover-fit.
        let vx = (map_rect_logical[0] * pixels_per_point)
            .clamp(0.0, (screen_size_px.width.saturating_sub(1)) as f32);
        let vy = (map_rect_logical[1] * pixels_per_point)
            .clamp(0.0, (screen_size_px.height.saturating_sub(1)) as f32);
        let vw = (map_rect_logical[2] * pixels_per_point)
            .clamp(1.0, (screen_size_px.width as f32 - vx).max(1.0));
        let vh = (map_rect_logical[3] * pixels_per_point)
            .clamp(1.0, (screen_size_px.height as f32 - vy).max(1.0));
        self.map_viewport_px = [vx, vy, vw, vh];
        self.camera.set_viewport(vw as u32, vh as u32);
        let cam_uniform = self.camera.uniform();
        self.renderer.queue.write_buffer(
            &self.renderer.camera_buf,
            0,
            bytemuck::cast_slice(&[cam_uniform]),
        );
        let map_w_world = (self.mesh_bounds_max[0] - self.mesh_bounds_min[0]).max(1.0);
        let map_h_world = (self.mesh_bounds_max[1] - self.mesh_bounds_min[1]).max(1.0);
        self.fit_extent_y = map_h_world.min(map_w_world / self.camera.aspect.max(1e-6));
        let zoom_scale = self.fit_extent_y / self.camera.extent_y.max(1.0);

        // ---- Wgpu passes ----
        let surface_texture = self.renderer.surface.get_current_texture()?;
        let resolve_view = surface_texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let msaa_view = self
            .renderer
            .msaa_view
            .as_ref()
            .expect("msaa_view present when the renderer was created with MSAA");

        // Update viewport (glyphon) to match the exact unobstructed map viewport.
        if let Some(ref mut ts) = self.text_system {
            ts.resize(&self.renderer.queue, vw as u32, vh as u32);
        }

        // Screen-space text overlays (glyphon): only re-shape when camera,
        // map viewport size, or text-layer flags actually change.
        let text_flags_mask = (self.layer_flags.coordinates as u8)
            | ((self.layer_flags.temperature as u8) << 1)
            | ((self.layer_flags.goods as u8) << 2)
            | ((self.layer_flags.rulers as u8) << 3)
            | ((self.layer_flags.burgs as u8) << 4)
            | ((self.layer_flags.labels as u8) << 5);
        let text_key = (
            vw as u32,
            vh as u32,
            [
                self.camera.center[0].to_bits(),
                self.camera.center[1].to_bits(),
                self.camera.extent_y.to_bits(),
            ],
            text_flags_mask,
            self.temp_unit as u8,
        );
        let mut text_prepared = false;
        if self.last_text_key != Some(text_key) {
            self.last_text_key = Some(text_key);
            text_prepared = true;
            let mut text_labels: Vec<vor_render::Label> = Vec::new();
            let surface = [vw, vh];

            // Graticule labels: font size follows the FMG formula
            // (`desired / scale**0.8` world units). Longitude labels ride the
            // viewport's top edge, latitude labels the left edge.
            if self.layer_flags.coordinates {
                let font_px = vor_render::coordinates::label_font_px(12.0, zoom_scale);
                for gl in &self.graticule_labels {
                    let margin = 4.0;
                    let xy = if gl.is_latitude {
                        let s = self.camera.world_to_screen([0.0, gl.world_y], surface);
                        [margin, s[1] - font_px * 0.6]
                    } else {
                        let s = self.camera.world_to_screen([gl.world_x, 0.0], surface);
                        [s[0] + margin, margin]
                    };
                    // FMG labels: fill #333333.
                    text_labels.push(vor_render::Label::new(
                        &gl.text,
                        xy[0],
                        xy[1],
                        font_px,
                        [0.2, 0.2, 0.2, 1.0],
                    ));
                }
            }

            // FMG `#tempLabels`: font-size 8px (world units → scales with zoom),
            // fill #000 at full opacity (overrides the group's 0.3 fill-opacity).
            if self.layer_flags.temperature {
                let font_px = (8.0 * zoom_scale).max(1.0);
                for tl in &self.temp_labels {
                    let s = self.camera.world_to_screen([tl.x, tl.y], surface);
                    if s[0] < -40.0
                        || s[1] < -40.0
                        || s[0] > surface[0] + 40.0
                        || s[1] > surface[1] + 40.0
                    {
                        continue;
                    }
                    text_labels.push(vor_render::Label::new(
                        vor_render::temperature::convert_temperature(tl.temp_c, self.temp_unit),
                        s[0],
                        s[1] - font_px * 0.6,
                        font_px,
                        [0.0, 0.0, 0.0, 1.0],
                    ));
                }
            }

            // FMG `g#wind`: 32px direction glyphs, fill inherited #003dff.
            if self.layer_flags.precipitation {
                let font_px = (32.0 * zoom_scale).max(1.0);
                for wg in &self.wind_glyphs {
                    let s = self.camera.world_to_screen([wg.x, wg.y], surface);
                    if s[0] < -60.0
                        || s[1] < -60.0
                        || s[0] > surface[0] + 60.0
                        || s[1] > surface[1] + 60.0
                    {
                        continue;
                    }
                    text_labels.push(vor_render::Label::new(
                        wg.ch.to_string(),
                        s[0],
                        s[1] - font_px * 0.7,
                        font_px,
                        [0.0, 0.24, 1.0, 1.0], // #003dff
                    ));
                }
            }

            // FMG `#goodsBurgs` value labels: 3.5px world units, fill #28282f.
            // Auto-hide when zoomed out so plates do not clutter the whole map.
            if self.layer_flags.goods && zoom_scale >= 1.5 {
                let font_px = (3.5 * zoom_scale).max(1.0);
                for pl in &self.goods_plate_labels {
                    let s = self.camera.world_to_screen([pl.x, pl.y], surface);
                    if s[0] < -30.0
                        || s[1] < -30.0
                        || s[0] > surface[0] + 30.0
                        || s[1] > surface[1] + 30.0
                    {
                        continue;
                    }
                    text_labels.push(vor_render::Label::new(
                        &pl.text,
                        s[0],
                        s[1] - font_px * 0.5,
                        font_px,
                        [0.157, 0.157, 0.184, 1.0],
                    ));
                }
            }

            // FMG `#ruler`: distance labels.
            if self.layer_flags.rulers {
                let font_px = (20.0 * zoom_scale).max(1.0);
                for rl in &self.ruler_labels {
                    let s = self.camera.world_to_screen([rl.x, rl.y], surface);
                    if s[0] < -80.0
                        || s[1] < -40.0
                        || s[0] > surface[0] + 80.0
                        || s[1] > surface[1] + 40.0
                    {
                        continue;
                    }
                    text_labels.push(vor_render::Label::new(
                        &rl.text,
                        s[0],
                        s[1] - font_px * 0.6,
                        font_px,
                        [0.24, 0.24, 0.24, 1.0], // #3d3d3d
                    ));
                }
            }

            // FMG `#labels > #burgLabels` with zoom LOD:
            // - Far out (< 1.35×): hidden so only state names show cleanly
            // - 1.35×+: capitals · 2.0×+: cities · 2.8×+: towns · 3.8×+: villages/other
            if self.layer_flags.burgs && self.layer_flags.labels && zoom_scale >= 1.35 {
                for b in &world.burgs {
                    if b.removed {
                        continue;
                    }
                    let min_zoom = match b.group.as_str() {
                        "capital" => 1.35,
                        "city" => 2.0,
                        "town" => 2.8,
                        _ => {
                            if b.is_capital {
                                1.35
                            } else {
                                3.8
                            }
                        }
                    };
                    if zoom_scale < min_zoom {
                        continue;
                    }
                    let (desired_size, dy_em) = burg_label_style(&b.group);
                    let font_world = ((desired_size + desired_size / zoom_scale.max(1e-6)) / 2.0
                        * 100.0)
                        .round()
                        / 100.0;
                    let font_px = (font_world * zoom_scale).max(1.0);
                    let s = self.camera.world_to_screen(b.position, surface);
                    if s[0] < -160.0
                        || s[1] < -40.0
                        || s[0] > surface[0] + 160.0
                        || s[1] > surface[1] + 40.0
                    {
                        continue;
                    }
                    let est_w = b.name.chars().count() as f32 * font_px * 0.52;
                    let lx = s[0] - est_w * 0.5;
                    let ly = s[1] - font_px * (1.15 - dy_em);
                    // Single crisp light shadow behind dark ink (2 buffers instead of 5).
                    text_labels.push(vor_render::Label::new(
                        &b.name,
                        lx + 0.9,
                        ly + 0.9,
                        font_px,
                        [1.0, 1.0, 1.0, 0.78],
                    ));
                    let ink = if b.is_capital || b.group == "capital" {
                        [0.14, 0.14, 0.19, 1.0]
                    } else {
                        [0.243, 0.243, 0.294, 1.0] // #3e3e4b
                    };
                    text_labels.push(vor_render::Label::new(&b.name, lx, ly, font_px, ink));
                }
            }

            if let Some(ref mut ts) = self.text_system {
                ts.prepare(&self.renderer.device, &self.renderer.queue, &text_labels);
            }
        }

        let mut encoder =
            self.renderer
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("vor-frame"),
                });

        // FMG auto-filter (invokeActiveZooming): the coastline drop-shadow is
        // applied while the zoom scale relative to the initial fit is ≤ 1.5
        // (a faint blur takes over above 2.6 — not replicated).
        let draw_opts = vor_render::layers::DrawOptions {
            coastline_shadow: zoom_scale <= vor_render::SHADOW_MAX_SCALE,
        };

        // Pass 1: map layers (renders to 4x MSAA, resolves to surface)
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("vor-map"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: msaa_view,
                    resolve_target: Some(&resolve_view),
                    ops: wgpu::Operations {
                        // Quiet deep slate outside the map bounds (matches workbench UI).
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.015,
                            g: 0.020,
                            b: 0.024,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: self.renderer.stencil_view().map(|view| {
                    wgpu::RenderPassDepthStencilAttachment {
                        view,
                        depth_ops: None,
                        stencil_ops: Some(wgpu::Operations {
                            // Clear the landmask every frame; layer 0 (the
                            // fractal landmass) stamps stencil = 1 right after.
                            load: wgpu::LoadOp::Clear(0),
                            store: wgpu::StoreOp::Store,
                        }),
                    }
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });

            // Render strictly inside the unobstructed map viewport (never
            // hidden behind the top bar or left sidebar).
            pass.set_viewport(vx, vy, vw, vh, 0.0, 1.0);
            pass.set_scissor_rect(vx as u32, vy as u32, vw as u32, vh as u32);

            // Ocean background: covers the world rectangle first (FMG #ocean),
            // then the tileable pattern rect (#oceanPattern, 20% opacity).
            self.renderer.draw_ocean(&mut pass);
            if let Some(ref pat) = self.ocean_pattern {
                pat.draw(&mut pass, &self.renderer.camera_bind);
            }

            // All map layers in the exact FMG `#viewbox` z-order (meshes and
            // line layers interleaved). PNG export iterates the same sequence.
            for item in self.layer_flags.draw_sequence(&self.dyn_ids, &draw_opts) {
                match item {
                    vor_render::layers::DrawItem::Mesh(idx) => {
                        if idx == self.dyn_ids.goods_burgs && zoom_scale < 1.5 {
                            continue;
                        }
                        self.renderer.draw_layer(&mut pass, idx);
                    }
                    vor_render::layers::DrawItem::Line(idx) => {
                        self.renderer.draw_line_layer(&mut pass, idx);
                    }
                    vor_render::layers::DrawItem::Texture => {
                        if let Some(ref tex) = self.texture_overlay {
                            // FMG `data-x`/`data-y` shift + stencil mask test
                            // (ref must match the mask pipelines).
                            tex.set_shift_world(&self.renderer.queue, self.texture_shift);
                            pass.set_stencil_reference(1);
                            tex.draw(&mut pass, &self.renderer.camera_bind);
                        }
                    }
                    vor_render::layers::DrawItem::Relief => {
                        if let Some(ref overlay) = self.relief_overlay {
                            overlay.draw(&mut pass, &self.renderer.camera_bind);
                        }
                    }
                    vor_render::layers::DrawItem::GoodsIcons => {
                        if let Some(ref overlay) = self.goods_overlay {
                            overlay.draw(&mut pass, &self.renderer.camera_bind);
                        }
                        if zoom_scale >= 1.5 {
                            if let Some(ref overlay) = self.goods_plate_overlay {
                                overlay.draw(&mut pass, &self.renderer.camera_bind);
                            }
                        }
                    }
                    // FMG `mask="url(#water)"`: stencil 0 = water.
                    vor_render::layers::DrawItem::Compass => {
                        if let Some(ref overlay) = self.compass_overlay {
                            pass.set_stencil_reference(0);
                            overlay.draw(&mut pass, &self.renderer.camera_bind);
                            // Restore the landmass-mask reference for masked
                            // layers drawn later in the sequence.
                            pass.set_stencil_reference(1);
                        }
                    }
                }
            }

            // FMG `#markers`: emoji icons baked into an atlas (glyphon has
            // no emoji font — tofu otherwise).
            if self.layer_flags.markers {
                if let Some(ref overlay) = self.marker_emoji_overlay {
                    overlay.draw(&mut pass, &self.renderer.camera_bind);
                }
            }

            // FMG `#labels > #states`: curved text overlay (after all fills).
            if self.layer_flags.labels && self.state_labels_bucket != i32::MIN {
                if let Some(ref overlay) = self.state_labels_overlay {
                    overlay.draw(&mut pass, &self.renderer.camera_bind);
                }
            }

            // Text overlay (glyphon, inside the MSAA pass)
            if let Some(ref ts) = self.text_system {
                ts.render(&mut pass);
            }
        }

        // Update egui buffers
        self.egui_renderer.update_buffers(
            &self.renderer.device,
            &self.renderer.queue,
            &mut encoder,
            &clipped,
            &screen_descriptor,
        );

        // Pass 2: egui overlay (on the already-resolved surface)
        {
            let mut pass = encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("vor-egui"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &resolve_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                })
                .forget_lifetime();
            self.egui_renderer
                .render(&mut pass, &clipped, &screen_descriptor);
        }

        self.renderer
            .queue
            .submit(std::iter::once(encoder.finish()));
        surface_texture.present();

        // Trim glyphon atlas AFTER rendering/submit, and only when prepared.
        if text_prepared {
            if let Some(ref mut ts) = self.text_system {
                ts.trim();
            }
        }

        // ---- Texture reload (if name changed) ----
        if self.texture_name != last_texture {
            self.texture_overlay = load_texture(
                &self.renderer.device,
                &self.renderer.queue,
                self.renderer.format,
                self.renderer.msaa_count,
                [0.0, 0.0],
                [self.world.grid.width, self.world.grid.height],
                self.renderer.camera_bind_layout(),
                &self.texture_name,
            );
        }

        // Incremental GPU layer updates for canvas brush strokes (no renderer teardown).
        let pending_flags = self.dirty_flags.take();
        if !pending_flags.is_empty() {
            self.has_unsaved_changes = true;
            if pending_flags.contains(vor_render::layers::DirtyFlags::EMBLEMS) {
                self.emblem_cache.invalidate();
            }
            let hm_opts = vor_render::isoline::HeightmapBandOptions {
                scheme: self.heightmap_scheme,
                skip: self.heightmap_skip,
                relax: self.heightmap_relax,
                terracing: self.heightmap_terracing,
                curved: self.heightmap_curved,
            };
            layer_sync::sync_dirty_layers(
                &mut self.renderer,
                &self.world,
                &self.dyn_ids,
                pending_flags,
                &hm_opts,
            );
        }

        // Structural edits mutate topology/labels; rebuild full GPU state while
        // preserving camera and active layers.
        if self.dirty {
            self.dirty = false;
            self.has_unsaved_changes = true;
            self.reload_requested = true;
        }

        // ---- Autosave (only when there are unsaved edits) ----
        if self.autosave_enabled && self.has_unsaved_changes {
            let elapsed = self.last_autosave.elapsed().as_secs_f32();
            if elapsed >= self.autosave_interval {
                let vorn_path = self.map_path.with_extension("vorn");
                match vor_format::save::save_world(&vorn_path, &self.world) {
                    Ok(_) => {
                        tracing::info!("autosave: {}", vorn_path.display());
                        self.last_autosave = Instant::now();
                        self.has_unsaved_changes = false;
                    }
                    Err(e) => {
                        tracing::warn!("autosave failed: {e}");
                    }
                }
            }
        }

        Ok(())
    }
}

async fn list_adapters() -> Vec<String> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
    instance
        .enumerate_adapters(wgpu::Backends::all())
        .iter()
        .map(|a| format!("{:?} {}", a.get_info().backend, a.get_info().name))
        .collect()
}

fn pick_cell(world: [f32; 2], points: &[[f32; 2]]) -> Option<usize> {
    let threshold = 400.0;
    points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let d2 = (p[0] - world[0]).powi(2) + (p[1] - world[1]).powi(2);
            (i, d2)
        })
        .filter(|&(_, d2)| d2 < threshold)
        .min_by(|&(_, a), &(_, b)| a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(i, _)| i)
}

/// Texture names available as map overlays.
/// "none" means no texture (disabled).
pub const TEXTURES: &[&str] = &[
    "none",
    "marble-big",
    "marble-small",
    "gray-paper",
    "folded-paper-big",
    "folded-paper-small",
    "soiled-paper",
    "antique-big",
    "antique-small",
    "ocean",
];

pub fn run_cli() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "vor_app=info,vor_render=info,vor_import=info".into()),
        )
        .init();

    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        let bin = args.first().map(String::as_str).unwrap_or("voronia");
        tracing::info!(
            "Voronia v{} — Native Fantasy Map Generator & Atlas Editor\n\
             Usage:\n  \
               {bin} [path-to-.map|.vorn] [--export-vorn] [--export-json <full|minimal|pack|grid>]\n  \
               {bin} --generate [--seed <seed>] [--width <px>] [--height <px>] [--cells <n>] [--template <name>] [--export-vorn|--export-svg|--export-json <mode>]",
            env!("CARGO_PKG_VERSION")
        );
        return Ok(());
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        tracing::info!("voronia {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let export_only = args.iter().any(|a| a == "--export-vorn");
    let export_svg = args.iter().any(|a| a == "--export-svg");
    let export_json_kind = if args.iter().any(|a| a == "--export-json") {
        let mode = arg_value(&args, "--export-json")
            .and_then(|s| vor_format::ExportJsonKind::from_cli_str(&s))
            .unwrap_or(vor_format::ExportJsonKind::Full);
        Some(mode)
    } else {
        None
    };
    let generate = args.iter().any(|a| a == "--generate" || a == "--new");

    if generate {
        let seed = arg_value(&args, "--seed").unwrap_or_default();
        let width = arg_value(&args, "--width")
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(1000);
        let height = arg_value(&args, "--height")
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(1000);
        let cells = arg_value(&args, "--cells")
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(10_000);
        let template = arg_value(&args, "--template");

        let request = worldgen::NewMapRequest {
            seed: seed.clone(),
            width,
            height,
            cells,
            template,
        };
        info!(
            "generating native map (seed={:?}, {width}x{height}, {cells} cells)",
            if seed.is_empty() { "random" } else { &seed }
        );
        let world = worldgen::generate_world(&request)
            .map_err(|e| anyhow::anyhow!("native generation: {e}"))?;
        worldgen::validate_world(&world).map_err(|e| anyhow::anyhow!("invalid world: {e}"))?;
        info!(
            "generated: {} cultures, {} states, {} burgs, {} provinces, {} rivers, {} religions, {} goods, {} markets, {} deals ({} burg↔market)",
            world.cultures.len() - 1,
            world.states.len() - 1,
            world.burgs.len() - 1,
            world.provinces.len() - 1,
            world.rivers.len(),
            world.religions.len() - 1,
            world.goods.len() - 1,
            world.markets.len(),
            world.deals.len(),
            world
                .deals
                .iter()
                .filter(|d| matches!(d.buyer_type, vor_core::entities::deal::DealEntityType::Burg))
                .count()
        );

        if export_svg {
            let svg_path = PathBuf::from(format!("generated-{}.svg", world.header.seed));
            svg_export::export_svg(&world, &svg_path)
                .map_err(|e| anyhow::anyhow!("save .svg: {e}"))?;
            info!("exported: {}", svg_path.display());
            return Ok(());
        }

        if let Some(kind) = export_json_kind {
            let json_path = PathBuf::from(format!(
                "generated-{}-{}.json",
                world.header.seed,
                kind.suffix()
            ));
            vor_format::export_json(&world, kind, &json_path)
                .map_err(|e| anyhow::anyhow!("save .json: {e}"))?;
            info!("exported: {}", json_path.display());
            return Ok(());
        }

        if export_only {
            let vorn_path = PathBuf::from(format!("generated-{}.vorn", world.header.seed));
            vor_format::save::save_world(&vorn_path, &world)
                .map_err(|e| anyhow::anyhow!("save .vorn: {e}"))?;
            info!("exported: {}", vorn_path.display());
            return Ok(());
        }

        let mesh = worldgen::landmass_mesh(&world);
        let cfg = ViewerConfig {
            map_path: PathBuf::from(format!("generated-{}.map", world.header.seed)),
            world,
            mesh,
            show_welcome: false,
        };
        return run(cfg).map_err(|e| anyhow::anyhow!("viewer: {e}"));
    }

    let Some(path) = positional_map_arg(&args) else {
        info!("no map argument given; generating initial showcase world with welcome screen");
        let request = worldgen::NewMapRequest {
            seed: "voronia".to_string(),
            width: 1280,
            height: 720,
            cells: 9000,
            template: Some("Continents".to_string()),
        };
        let world = worldgen::generate_world(&request)?;
        let mesh = worldgen::landmass_mesh(&world);
        let cfg = ViewerConfig {
            map_path: PathBuf::from("voronia-world.vorn"),
            world,
            mesh,
            show_welcome: true,
        };
        return run(cfg).map_err(|e| anyhow::anyhow!("viewer: {e}"));
    };
    info!("loading map: {}", path.display());

    let world = if path.extension().is_some_and(|e| e == "vorn") {
        let (world, _meta) =
            vor_format::load::load(&path).map_err(|e| anyhow::anyhow!("load .vorn: {e}"))?;
        world
    } else {
        let bytes = std::fs::read(&path)?;
        let raw = vor_import::mapfile::raw::parse(&bytes)
            .map_err(|e| anyhow::anyhow!("parse .map: {e}"))?;
        vor_import::mapfile::Loader::load(&raw)
            .map_err(|e| anyhow::anyhow!("Loader::load: {e}"))?
            .world
    };

    if let Some(kind) = export_json_kind {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("voronia");
        let json_path = path.with_file_name(format!("{stem}-{}.json", kind.suffix()));
        vor_format::export_json(&world, kind, &json_path)
            .map_err(|e| anyhow::anyhow!("save .json: {e}"))?;
        info!("exported: {}", json_path.display());
        return Ok(());
    }

    if export_only {
        let vorn_path = path.with_extension("vorn");
        vor_format::save::save_world(&vorn_path, &world)
            .map_err(|e| anyhow::anyhow!("save .vorn: {e}"))?;
        info!("exported: {}", vorn_path.display());
        return Ok(());
    }

    let landmass_mesh = build_fractal_landmass_mesh(
        &world.pack.vertices,
        &world.pack.features,
        world.grid.width,
        world.grid.height,
        |_feat| [1.0, 1.0, 1.0, 1.0],
        &FractalSettings {
            seed: world.header.seed.parse::<u64>().unwrap_or(0),
            ..Default::default()
        },
    );
    info!(
        "landmass mesh (features): {} vertices, {} indices",
        landmass_mesh.vertices.len(),
        landmass_mesh.indices.len()
    );
    let cfg = ViewerConfig {
        map_path: path,
        world,
        mesh: landmass_mesh,
        show_welcome: false,
    };
    run(cfg).map_err(|e| anyhow::anyhow!("viewer: {e}"))
}

/// Reads `--key value` from the raw argv.
fn arg_value(args: &[String], key: &str) -> Option<String> {
    args.iter()
        .position(|a| a == key)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

/// Finds the first positional map path argument, skipping known `--flag value` pairs.
fn positional_map_arg(args: &[String]) -> Option<PathBuf> {
    let mut skip_next = false;
    for arg in args.iter().skip(1) {
        if skip_next {
            skip_next = false;
            continue;
        }
        if matches!(
            arg.as_str(),
            "--export-json" | "--seed" | "--width" | "--height" | "--cells" | "--template"
        ) {
            skip_next = true;
            continue;
        }
        if arg.starts_with('-') {
            continue;
        }
        return Some(PathBuf::from(arg));
    }
    None
}
