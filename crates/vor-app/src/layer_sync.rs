//! Incremental GPU layer synchronization using [`DirtyFlags`].
//!
//! Instead of tearing down and recreating the entire wgpu [`Renderer`],
//! pipelines, fonts, and textures on every brush stroke, this module rebuilds
//! only the affected GPU layer buffers in place.

use vor_core::World;
use vor_render::biome::{biome_colors_from_catalog, build_biome_isolines_meshes};
use vor_render::border::{build_border_mesh, BorderKind};
use vor_render::burg::build_burg_icons_mesh;
use vor_render::culture_layer::{build_culture_mesh, build_culture_stroke_mesh};
use vor_render::isoline::{build_heightmap_band_mesh_with, HeightmapBandOptions};
use vor_render::layers::{DirtyFlags, DynamicLayerIds, LayerFlags};
use vor_render::province_layer::build_province_mesh;
use vor_render::religion_layer::build_religion_mesh;
use vor_render::river::build_river_mesh;
use vor_render::route_layer::build_route_group_meshes;
use vor_render::state_layer::build_state_mesh;
use vor_render::zone_layer::build_zone_hatch_mesh;
use vor_render::Renderer;

/// Rebuilds only the GPU layer buffers flagged in `flags` without recreating
/// the renderer or untouched layers.
pub fn sync_dirty_layers(
    renderer: &mut Renderer,
    world: &World,
    dyn_ids: &DynamicLayerIds,
    flags: DirtyFlags,
    heightmap_opts: &HeightmapBandOptions,
) {
    if flags.is_empty() {
        return;
    }

    let need_water = flags.contains(DirtyFlags::STATES)
        || flags.contains(DirtyFlags::PROVINCES)
        || flags.contains(DirtyFlags::CULTURES)
        || flags.contains(DirtyFlags::RELIGIONS);
    let is_water: Vec<bool> = if need_water {
        world.pack.cells.height.iter().map(|&h| h < 20).collect()
    } else {
        Vec::new()
    };

    if flags.contains(DirtyFlags::HEIGHTMAP) {
        let mesh = build_heightmap_band_mesh_with(&world.pack, heightmap_opts);
        renderer.update_layer(LayerFlags::LAYER_HEIGHTMAP, &mesh);
    }

    if flags.contains(DirtyFlags::BIOMES) {
        let biome_colors = biome_colors_from_catalog(&world.biomes);
        let iso = build_biome_isolines_meshes(&world.pack, &biome_colors);
        renderer.update_layer(LayerFlags::LAYER_BIOMES, &iso.fill);
        renderer.update_layer(dyn_ids.biome_gap, &iso.gap);
    }

    if flags.contains(DirtyFlags::STATES) {
        let fill = build_state_mesh(&world.pack.vertices, &world.pack, &world.states, &is_water);
        let border = build_border_mesh(&world.pack, BorderKind::State);
        renderer.update_layer(LayerFlags::LAYER_STATE_FILL, &fill);
        renderer.update_layer(LayerFlags::LAYER_BORDER_STATE, &border);
    }

    if flags.contains(DirtyFlags::PROVINCES) {
        let fill = build_province_mesh(
            &world.pack.vertices,
            &world.pack,
            &world.provinces,
            &is_water,
        );
        let border = build_border_mesh(&world.pack, BorderKind::Province);
        renderer.update_layer(LayerFlags::LAYER_PROVINCE_FILL, &fill);
        renderer.update_layer(LayerFlags::LAYER_BORDER_PROVINCE, &border);
    }

    if flags.contains(DirtyFlags::CULTURES) {
        let fill = build_culture_mesh(
            &world.pack.vertices,
            &world.pack,
            &world.cultures,
            &is_water,
        );
        let stroke = build_culture_stroke_mesh(&world.pack);
        let border = build_border_mesh(&world.pack, BorderKind::Culture);
        renderer.update_layer(LayerFlags::LAYER_CULTURE_FILL, &fill);
        renderer.update_layer(dyn_ids.culture_stroke, &stroke);
        renderer.update_layer(LayerFlags::LAYER_BORDER_CULTURE, &border);
    }

    if flags.contains(DirtyFlags::RELIGIONS) {
        let fill = build_religion_mesh(
            &world.pack.vertices,
            &world.pack,
            &world.religions,
            &is_water,
        );
        renderer.update_layer(LayerFlags::LAYER_RELIGION_FILL, &fill);
    }

    if flags.contains(DirtyFlags::ZONES) {
        let mesh = build_zone_hatch_mesh(&world.pack, &world.zones);
        renderer.update_layer(LayerFlags::LAYER_ZONES, &mesh);
    }

    if flags.contains(DirtyFlags::RIVERS) {
        let mesh = build_river_mesh(
            &world.pack.points,
            &world.pack.cells.flux,
            &world.rivers,
            world.settings.distance_scale,
            world.grid.width,
            world.grid.height,
        );
        renderer.update_layer(LayerFlags::LAYER_RIVERS, &mesh);
    }

    if flags.contains(DirtyFlags::ROUTES) {
        let routes = build_route_group_meshes(&world.routes);
        renderer.update_layer(dyn_ids.routes_roads, &routes.roads);
        renderer.update_layer(dyn_ids.routes_trails, &routes.trails);
        renderer.update_layer(dyn_ids.routes_searoutes, &routes.searoutes);
    }

    if flags.contains(DirtyFlags::BURGS) {
        let mesh = build_burg_icons_mesh(&world.burgs);
        renderer.update_layer(LayerFlags::LAYER_BURGS, &mesh);
    }
}
