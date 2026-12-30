//! 1-to-1 Azgaar Fantasy Map Generator JSON exporter.
//!
//! Mirrors FMG `src/services/io/export-json.ts` across all four official export
//! modes (`Full`, `Minimal`, `PackCells`, `GridCells`), using FMG's exact field
//! names, 1-based sentinel placeholders (`features[0] = 0`, `burgs[0] = {}`,
//! `provinces[0] = 0`), and coordinate keys (`lonW`/`lonE` + `lonL`/`lonR`) for
//! cross-version compatibility with Azgaar FMG `1.108.x` through `1.138+` and
//! third-party consumers (Foundry VTT, Obsidian, LegendKeeper, World Anvil).

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Map, Value};
use vor_core::entities::culture::CultureType;
use vor_core::entities::religion::{ReligionExpansion, ReligionType};
use vor_core::entities::route::RouteGroup;
use vor_core::entities::state::GovernmentForm;
use vor_core::feature::{Feature, FeatureType, LakeGroup, LandGroup};
use vor_core::World;

use crate::FormatError;

/// Official FMG JSON export modes (`exportToJson(type)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportJsonKind {
    /// Complete map export: `info`, `settings`, `mapCoordinates`, `pack`, `grid`,
    /// `biomesData`, `notes`, `nameBases`.
    Full,
    /// Metadata + entity catalogs without per-cell/vertex arrays.
    Minimal,
    /// `info` + `cells` (full `pack` object).
    PackCells,
    /// `info` + `cells` (full `grid` object).
    GridCells,
}

impl ExportJsonKind {
    /// Short CLI / filename suffix matching FMG conventions.
    pub fn suffix(self) -> &'static str {
        match self {
            Self::Full => "Full",
            Self::Minimal => "Minimal",
            Self::PackCells => "PackCells",
            Self::GridCells => "GridCells",
        }
    }

    /// Parses a CLI mode name (`full`, `minimal`, `pack`, `grid`).
    pub fn from_cli_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "full" => Some(Self::Full),
            "minimal" => Some(Self::Minimal),
            "pack" | "packcells" | "pack-cells" => Some(Self::PackCells),
            "grid" | "gridcells" | "grid-cells" => Some(Self::GridCells),
            _ => None,
        }
    }
}

/// Builds the 1-to-1 FMG JSON document as a `serde_json::Value`.
pub fn to_json_value(world: &World, kind: ExportJsonKind) -> Value {
    match kind {
        ExportJsonKind::Full => json!({
            "info": build_info(world),
            "settings": build_settings(world),
            "mapCoordinates": build_map_coordinates(world),
            "pack": build_pack_data(world),
            "grid": build_grid_data(world),
            "biomesData": build_biomes_data(world),
            "notes": build_notes(world),
            "nameBases": build_name_bases(world),
        }),
        ExportJsonKind::Minimal => json!({
            "info": build_info(world),
            "settings": build_settings(world),
            "mapCoordinates": build_map_coordinates(world),
            "pack": build_minimal_pack_data(world),
            "biomesData": build_biomes_data(world),
            "notes": build_notes(world),
            "nameBases": build_name_bases(world),
        }),
        ExportJsonKind::PackCells => json!({
            "info": build_info(world),
            "cells": build_pack_data(world),
        }),
        ExportJsonKind::GridCells => json!({
            "info": build_info(world),
            "cells": build_grid_data(world),
        }),
    }
}

/// Serializes the 1-to-1 FMG JSON document to a UTF-8 JSON string.
pub fn to_json_string(world: &World, kind: ExportJsonKind) -> Result<String, FormatError> {
    let val = to_json_value(world, kind);
    Ok(serde_json::to_string(&val)?)
}

/// Writes the 1-to-1 FMG JSON document to `path`.
pub fn export_json(world: &World, kind: ExportJsonKind, path: &Path) -> Result<(), FormatError> {
    let text = to_json_string(world, kind)?;
    std::fs::write(path, text)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Top-level sections
// ---------------------------------------------------------------------------

fn build_info(world: &World) -> Value {
    let version = if world.header.version.is_empty() {
        "1.138.0"
    } else {
        world.header.version.as_str()
    };
    let map_name = if world.settings.map_name.is_empty() {
        "Voronia Map"
    } else {
        world.settings.map_name.as_str()
    };
    let width = if world.header.graph_width > 0 {
        world.header.graph_width
    } else {
        world.grid.width.round() as u32
    };
    let height = if world.header.graph_height > 0 {
        world.header.graph_height
    } else {
        world.grid.height.round() as u32
    };
    json!({
        "version": version,
        "description": "Azgaar's Fantasy Map Generator output (exported by Voronia): azgaar.github.io/Fantasy-map-generator",
        "exportedAt": iso8601_utc_now(),
        "mapName": map_name,
        "width": width,
        "height": height,
        "seed": world.header.seed,
        "mapId": world.header.map_id,
    })
}

fn build_settings(world: &World) -> Value {
    let s = &world.settings;
    json!({
        "distanceUnit": if s.distance_unit.is_empty() { "km" } else { s.distance_unit.as_str() },
        "distanceScale": s.distance_scale,
        "areaUnit": if s.area_unit.is_empty() { "square" } else { s.area_unit.as_str() },
        "heightUnit": if s.height_unit.is_empty() { "m" } else { s.height_unit.as_str() },
        "heightExponent": s.height_exponent.to_string(),
        "temperatureScale": if s.temperature_unit.is_empty() { "°C" } else { s.temperature_unit.as_str() },
        "populationRate": s.population_rate,
        "urbanization": s.urbanization,
        "options": s.options,
        "mapName": s.map_name,
        "hideLabels": s.hide_labels,
        "stylePreset": s.style_preset.as_deref().unwrap_or("default"),
        "rescaleLabels": s.rescale_labels,
        "urbanDensity": s.urban_density,
    })
}

fn build_map_coordinates(world: &World) -> Value {
    let c = &world.coordinates;
    let lon_t = c.lon_r - c.lon_l;
    let mut map = Map::new();
    // Merge any preserved extras first so canonical fields below stay up-to-date.
    if let Value::Object(extras) = &c.extras {
        for (k, v) in extras {
            map.insert(k.clone(), v.clone());
        }
    }
    map.insert("latT".into(), json!(c.lat_t));
    map.insert("latN".into(), json!(c.lat_n));
    map.insert("latS".into(), json!(c.lat_s));
    map.insert("lonT".into(), json!(lon_t));
    // Emit both lonW/lonE (FMG 1.108–1.138 export-json) and lonL/lonR (older slots).
    map.insert("lonW".into(), json!(c.lon_l));
    map.insert("lonE".into(), json!(c.lon_r));
    map.insert("lonL".into(), json!(c.lon_l));
    map.insert("lonR".into(), json!(c.lon_r));
    Value::Object(map)
}

fn build_biomes_data(world: &World) -> Value {
    let mut i = Vec::with_capacity(world.biomes.len());
    let mut name = Vec::with_capacity(world.biomes.len());
    let mut color = Vec::with_capacity(world.biomes.len());
    let mut habitability = Vec::with_capacity(world.biomes.len());
    let mut cost = Vec::with_capacity(world.biomes.len());
    for b in &world.biomes {
        i.push(b.id);
        name.push(b.name.as_str());
        color.push(b.color.as_str());
        habitability.push(b.habitability);
        cost.push(b.move_cost);
    }
    json!({
        "i": i,
        "name": name,
        "color": color,
        "habitability": habitability,
        "cost": cost,
    })
}

fn build_notes(world: &World) -> Value {
    let list: Vec<Value> = world
        .notes
        .iter()
        .map(|n| {
            let (name, legend) = match n.content.split_once("\n\n") {
                Some((head, body)) => (head, body),
                None => (n.content.as_str(), ""),
            };
            json!({
                "id": format!("note{}", n.id),
                "name": name,
                "legend": legend,
            })
        })
        .collect();
    Value::Array(list)
}

fn build_name_bases(world: &World) -> Value {
    let list: Vec<Value> = world
        .namebases
        .iter()
        .map(|nb| {
            let mut obj = Map::new();
            obj.insert("name".into(), json!(nb.name));
            obj.insert("i".into(), json!(nb.id));
            obj.insert("min".into(), json!(nb.min_length));
            obj.insert("max".into(), json!(nb.max_length));
            obj.insert("d".into(), json!(nb.d));
            obj.insert("m".into(), json!(nb.m));
            obj.insert("b".into(), json!(nb.b));
            if let Some(p) = nb.multiword_probability {
                obj.insert("prob".into(), json!(p));
            }
            Value::Object(obj)
        })
        .collect();
    Value::Array(list)
}

// ---------------------------------------------------------------------------
// Pack & Grid sections
// ---------------------------------------------------------------------------

fn build_minimal_pack_data(world: &World) -> Value {
    json!({
        "features": build_features(&world.pack.features),
        "cultures": build_cultures(world),
        "burgs": build_burgs(world),
        "states": build_states(world),
        "provinces": build_provinces(world),
        "religions": build_religions(world),
        "rivers": build_rivers(world),
        "goods": world.goods,
        "markers": build_markers(world),
        "markets": world.markets,
        "deals": world.deals,
        "routes": build_routes(world),
        "zones": build_zones(world),
        "measurers": build_measurers(world),
    })
}

fn build_pack_data(world: &World) -> Value {
    let pack = &world.pack;
    let n = pack.points.len();

    // Derive FMG `haven` and `harbor` from coastal land cell adjacency.
    let mut haven = vec![0u32; n];
    let mut harbor = vec![0u8; n];
    for c in 0..n {
        if pack.cells.water_type.get(c).copied().unwrap_or(0) == 1 {
            let p = pack.points[c];
            let mut best_water: Option<(f32, u32)> = None;
            let mut water_count: u8 = 0;
            if let Some(neighbors) = pack.cells.adjacency.get(c) {
                for &nb in neighbors {
                    let ni = nb as usize;
                    if ni < n && pack.cells.height.get(ni).copied().unwrap_or(0) < 20 {
                        water_count = water_count.saturating_add(1);
                        let q = pack.points[ni];
                        let d2 = (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2);
                        if best_water.is_none_or(|(best_d2, _)| d2 < best_d2) {
                            best_water = Some((d2, nb));
                        }
                    }
                }
            }
            harbor[c] = water_count;
            if let Some((_, w)) = best_water {
                haven[c] = w;
            }
        }
    }

    let mut cells = Vec::with_capacity(n);
    for c in 0..n {
        let mut cell_routes = Map::new();
        if let Some(rf) = pack.cells.routes.get(c) {
            for &(dest, rid) in &rf.to {
                cell_routes.insert(dest.to_string(), json!(rid));
            }
        }
        let routes_val = if cell_routes.is_empty() {
            Value::Null
        } else {
            Value::Object(cell_routes)
        };

        cells.push(json!({
            "i": c,
            "v": pack.vertices.cell_rings.get(c).cloned().unwrap_or_default(),
            "c": pack.cells.adjacency.get(c).cloned().unwrap_or_default(),
            "p": pack.points[c],
            "g": pack.cells.grid_id.get(c).copied().unwrap_or(0),
            "h": pack.cells.height.get(c).copied().unwrap_or(0),
            "area": pack.cells.area_px.get(c).copied().unwrap_or(0),
            "f": pack.cells.feature_id.get(c).copied().unwrap_or(0),
            "t": pack.cells.water_type.get(c).copied().unwrap_or(0),
            "haven": haven[c],
            "harbor": harbor[c],
            "fl": pack.cells.flux.get(c).copied().unwrap_or(0),
            "r": pack.cells.river.get(c).copied().unwrap_or(0),
            "conf": pack.cells.confluence.get(c).copied().unwrap_or(0),
            "biome": pack.cells.biome.get(c).copied().unwrap_or(0),
            "s": pack.cells.score.get(c).copied().unwrap_or(0),
            "pop": pack.cells.population.get(c).copied().unwrap_or(0.0),
            "culture": pack.cells.culture.get(c).copied().unwrap_or(0),
            "burg": pack.cells.burg.get(c).copied().unwrap_or(0),
            "routes": routes_val,
            "state": pack.cells.state.get(c).copied().unwrap_or(0),
            "religion": pack.cells.religion.get(c).copied().unwrap_or(0),
            "province": pack.cells.province.get(c).copied().unwrap_or(0),
            "good": pack.cells.good.get(c).copied().unwrap_or(0),
            "market": pack.cells.market.get(c).copied().unwrap_or(0),
        }));
    }

    let vertices = build_vertices(&pack.vertices);

    json!({
        "cells": cells,
        "vertices": vertices,
        "features": build_features(&pack.features),
        "cultures": build_cultures(world),
        "burgs": build_burgs(world),
        "states": build_states(world),
        "provinces": build_provinces(world),
        "religions": build_religions(world),
        "rivers": build_rivers(world),
        "goods": world.goods,
        "markers": build_markers(world),
        "markets": world.markets,
        "deals": world.deals,
        "routes": build_routes(world),
        "zones": build_zones(world),
        "measurers": build_measurers(world),
    })
}

fn build_grid_data(world: &World) -> Value {
    let grid = &world.grid;
    let n = grid.points.len();
    let mut cells = Vec::with_capacity(n);
    for c in 0..n {
        cells.push(json!({
            "i": c,
            "v": grid.vertices.cell_rings.get(c).cloned().unwrap_or_default(),
            "c": grid.vertices.cell_neighbors.get(c).cloned().unwrap_or_default(),
            "b": grid.vertices.cell_border.get(c).copied().unwrap_or(0),
            "f": grid.cells.feature_id.get(c).copied().unwrap_or(0),
            "t": grid.cells.water_type.get(c).copied().unwrap_or(0),
            "h": grid.cells.height.get(c).copied().unwrap_or(0),
            "temp": grid.cells.temperature.get(c).copied().unwrap_or(0),
            "prec": grid.cells.precipitation.get(c).copied().unwrap_or(0),
        }));
    }

    json!({
        "cells": cells,
        "vertices": build_vertices(&grid.vertices),
        "cellsDesired": grid.cells_desired,
        "spacing": grid.spacing,
        "cellsY": grid.cells_y,
        "cellsX": grid.cells_x,
        "points": grid.points,
        "boundary": grid.boundary,
        "seed": world.header.seed,
        "features": build_features(&world.pack.features),
    })
}

fn build_vertices(v: &vor_core::voronoi::VoronoiVertices) -> Vec<Value> {
    let n = v.positions.len();
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        out.push(json!({
            "i": i,
            "p": v.positions[i],
            "v": v.adjacent_vertices.get(i).copied().unwrap_or([-1, -1, -1]),
            "c": v.adjacent_cells.get(i).copied().unwrap_or([-1, -1, -1]),
        }));
    }
    out
}

// ---------------------------------------------------------------------------
// Entity catalog mappers (exact FMG JSON keys)
// ---------------------------------------------------------------------------

fn build_features(features: &[Feature]) -> Value {
    let mut out = Vec::with_capacity(features.len().max(1));
    // FMG always stores numeric `0` at slot 0.
    out.push(json!(0));
    for f in features {
        if f.id == 0 {
            continue;
        }
        let kind_str = match f.kind {
            FeatureType::Ocean => "ocean",
            FeatureType::Island => "island",
            FeatureType::Lake => "lake",
        };
        let group_str = if f.is_land {
            match f.land_group.unwrap_or(LandGroup::Island) {
                LandGroup::Continent => "continent",
                LandGroup::Island => "island",
                LandGroup::Isle => "isle",
                LandGroup::LakeIsland => "lake_island",
            }
        } else if f.kind == FeatureType::Lake {
            match f.lake_group.unwrap_or(LakeGroup::Freshwater) {
                LakeGroup::Freshwater => "freshwater",
                LakeGroup::Salt => "salt",
                LakeGroup::Dry => "dry",
                LakeGroup::Sinkhole => "sinkhole",
                LakeGroup::Lava => "lava",
                LakeGroup::Frozen => "frozen",
            }
        } else {
            "ocean"
        };
        let mut obj = Map::new();
        obj.insert("i".into(), json!(f.id));
        obj.insert("land".into(), json!(f.is_land));
        obj.insert("border".into(), json!(f.touches_border));
        obj.insert("type".into(), json!(kind_str));
        obj.insert("cells".into(), json!(f.cell_count));
        obj.insert("firstCell".into(), json!(f.first_cell));
        obj.insert("group".into(), json!(group_str));
        if !f.perimeter_vertices.is_empty() {
            obj.insert("vertices".into(), json!(f.perimeter_vertices));
        }
        if !f.shoreline.is_empty() {
            obj.insert("shoreline".into(), json!(f.shoreline));
        }
        if f.kind == FeatureType::Lake {
            obj.insert("height".into(), json!(f.lake_height));
        }
        if let Some(ref name) = f.name {
            obj.insert("name".into(), json!(name));
        }
        out.push(Value::Object(obj));
    }
    Value::Array(out)
}

fn build_cultures(world: &World) -> Value {
    let list: Vec<Value> = world
        .cultures
        .iter()
        .map(|c| {
            json!({
                "name": c.name,
                "i": c.id,
                "base": c.namebase_id,
                "origins": c.origins,
                "shield": c.shield.payload,
                "center": c.center_cell,
                "code": c.code,
                "color": c.color,
                "expansionism": c.expansionism,
                "type": culture_type_str(c.kind),
                "area": c.area_px,
                "cells": c.cells,
                "rural": c.rural_pop,
                "urban": c.urban_pop,
                "lock": c.locked,
                "removed": c.removed,
            })
        })
        .collect();
    Value::Array(list)
}

fn build_burgs(world: &World) -> Value {
    let mut out = Vec::with_capacity(world.burgs.len().max(1));
    out.push(json!({}));
    for b in &world.burgs {
        if b.id == 0 {
            continue;
        }
        let production: Vec<Value> = b
            .production
            .iter()
            .map(|p| json!({ "goodId": p.good_id, "units": p.units }))
            .collect();
        out.push(json!({
            "cell": b.cell,
            "x": b.position[0],
            "y": b.position[1],
            "state": b.state,
            "i": b.id,
            "culture": b.culture,
            "name": b.name,
            "feature": b.feature,
            "capital": u8::from(b.is_capital),
            "port": b.port_feature.unwrap_or(0),
            "population": b.population,
            "type": culture_type_str(b.kind),
            "coa": b.coat_of_arms.payload,
            "citadel": u8::from(b.has_citadel),
            "plaza": u8::from(b.has_plaza),
            "walls": u8::from(b.has_walls),
            "shanty": u8::from(b.has_shanty),
            "temple": u8::from(b.has_temple),
            "group": b.group,
            "treasury": b.treasury,
            "product": b.product,
            "production": production,
            "lock": b.locked,
            "removed": b.removed,
        }));
    }
    Value::Array(out)
}

fn build_states(world: &World) -> Value {
    let list: Vec<Value> = world
        .states
        .iter()
        .map(|s| {
            let capital_id = world
                .burgs
                .iter()
                .find(|b| b.id > 0 && !b.removed && b.state == s.id && b.is_capital)
                .map(|b| b.id)
                .unwrap_or(0);
            let form_str = government_form_str(s.form);
            json!({
                "i": s.id,
                "name": s.name,
                "color": s.color,
                "expansionism": s.expansionism,
                "capital": capital_id,
                "type": culture_type_str(s.kind),
                "center": s.center_cell,
                "culture": s.culture,
                "form": form_str,
                "formName": form_str,
                "fullName": if s.full_name.is_empty() { s.name.as_str() } else { s.full_name.as_str() },
                "pole": s.pole_of_inaccessibility,
                "cells": s.cell_count,
                "area": s.area_px,
                "burgs": s.burg_count,
                "rural": s.rural_pop,
                "urban": s.urban_pop,
                "neighbors": s.neighbors,
                "provinces": s.provinces,
                "coa": s.coat_of_arms.payload,
                "diplomacy": s.diplomacy,
                "campaigns": s.campaigns,
                "military": s.military,
                "salesTax": s.sales_tax,
                "lock": s.locked,
                "removed": s.removed,
            })
        })
        .collect();
    Value::Array(list)
}

fn build_provinces(world: &World) -> Value {
    let mut out = Vec::with_capacity(world.provinces.len().max(1));
    out.push(json!(0));
    for p in &world.provinces {
        if p.id == 0 {
            continue;
        }
        out.push(json!({
            "i": p.id,
            "state": p.state,
            "center": p.center_cell,
            "burg": p.capital.unwrap_or(0),
            "name": p.name,
            "culture": p.culture,
            "color": p.color,
            "pole": p.pole_of_inaccessibility,
            "cells": p.cells,
            "area": p.area_px,
            "burgs": p.burgs,
            "rural": p.rural_pop,
            "urban": p.urban_pop,
            "lock": p.locked,
            "removed": p.removed,
        }));
    }
    Value::Array(out)
}

fn build_religions(world: &World) -> Value {
    let list: Vec<Value> = world
        .religions
        .iter()
        .map(|r| {
            json!({
                "i": r.id,
                "name": r.name,
                "color": r.color,
                "type": religion_type_str(r.kind),
                "expansion": religion_expansion_str(r.expansion),
                "expansionism": r.expansionism,
                "center": r.center_cell,
                "cells": r.cells,
                "area": r.area_px,
                "origins": r.origins,
                "lock": r.locked,
                "removed": r.removed,
            })
        })
        .collect();
    Value::Array(list)
}

fn build_rivers(world: &World) -> Value {
    let list: Vec<Value> = world
        .rivers
        .iter()
        .filter(|r| r.id > 0)
        .map(|r| {
            json!({
                "i": r.id,
                "source": r.source_cell,
                "mouth": r.mouth_cell,
                "discharge": r.discharge_m3s,
                "length": r.length_km,
                "width": r.width_km,
                "widthFactor": r.width_factor,
                "sourceWidth": r.source_width_km,
                "parent": r.parent_river.unwrap_or(0),
                "cells": r.cell_path,
                "basin": r.basin_id,
                "name": r.name,
                "type": r.type_name,
            })
        })
        .collect();
    Value::Array(list)
}

fn build_markers(world: &World) -> Value {
    let list: Vec<Value> = world
        .markers
        .iter()
        .map(|m| {
            json!({
                "i": m.id,
                "icon": m.icon,
                "type": m.kind,
                "dx": m.label_dx,
                "px": m.label_px,
                "x": m.position[0],
                "y": m.position[1],
                "cell": m.cell,
                "legend": m.legend,
                "note": m.note_id,
                "size": m.size,
                "removed": m.removed,
            })
        })
        .collect();
    Value::Array(list)
}

fn build_routes(world: &World) -> Value {
    let list: Vec<Value> = world
        .routes
        .iter()
        .map(|r| {
            let group = match r.group {
                RouteGroup::Roads => "roads",
                RouteGroup::Trails => "trails",
                RouteGroup::Searoutes => "searoutes",
            };
            json!({
                "i": r.id,
                "group": group,
                "feature": r.feature,
                "points": r.points,
                "length": r.length,
            })
        })
        .collect();
    Value::Array(list)
}

fn build_zones(world: &World) -> Value {
    let list: Vec<Value> = world
        .zones
        .iter()
        .map(|z| {
            json!({
                "i": z.id,
                "name": z.name,
                "type": z.kind,
                "color": z.color,
                "cells": z.cells,
                "style": z.style,
                "description": z.description,
                "hidden": z.hidden,
            })
        })
        .collect();
    Value::Array(list)
}

fn build_measurers(world: &World) -> Value {
    let list: Vec<Value> = world
        .measurers
        .iter()
        .map(|m| {
            json!({
                "i": m.id,
                "type": m.kind,
                "name": m.name,
                "points": m.points,
                "length": m.length,
            })
        })
        .collect();
    Value::Array(list)
}

// ---------------------------------------------------------------------------
// Enum helpers & UTC timestamp
// ---------------------------------------------------------------------------

fn culture_type_str(k: CultureType) -> &'static str {
    match k {
        CultureType::Generic => "Generic",
        CultureType::River => "River",
        CultureType::Lake => "Lake",
        CultureType::Naval => "Naval",
        CultureType::Nomadic => "Nomadic",
        CultureType::Hunting => "Hunting",
        CultureType::Highland => "Highland",
    }
}

fn government_form_str(f: GovernmentForm) -> &'static str {
    match f {
        GovernmentForm::Monarchy => "Monarchy",
        GovernmentForm::Republic => "Republic",
        GovernmentForm::Theocracy => "Theocracy",
        GovernmentForm::Union => "Union",
        GovernmentForm::Anarchy => "Anarchy",
    }
}

fn religion_type_str(t: ReligionType) -> &'static str {
    match t {
        ReligionType::Folk => "Folk",
        ReligionType::Organized => "Organized",
        ReligionType::Heresy => "Heresy",
        ReligionType::Cult => "Cult",
    }
}

fn religion_expansion_str(e: ReligionExpansion) -> &'static str {
    match e {
        ReligionExpansion::Culture => "culture",
        ReligionExpansion::State => "state",
        ReligionExpansion::Global => "global",
    }
}

/// Formats `SystemTime::now()` as an ISO-8601 UTC string (`YYYY-MM-DDTHH:MM:SSZ`)
/// without external date crates.
fn iso8601_utc_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    let sec = rem % 60;
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{min:02}:{sec:02}Z")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load_sorvik() -> World {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../vor-import/tests/reference/Sorvik-2026-07-24-23-39.map"
        );
        let bytes = std::fs::read(path).expect("read Sorvik fixture");
        let raw = vor_import::mapfile::raw::parse(&bytes).expect("parse raw");
        vor_import::mapfile::Loader::load(&raw)
            .expect("load Sorvik")
            .world
    }

    #[test]
    fn full_json_matches_fmg_schema_on_sorvik() {
        let world = load_sorvik();
        let doc = to_json_value(&world, ExportJsonKind::Full);

        // Top-level FMG Full JSON keys.
        for key in [
            "info",
            "settings",
            "mapCoordinates",
            "pack",
            "grid",
            "biomesData",
            "notes",
            "nameBases",
        ] {
            assert!(doc.get(key).is_some(), "missing top-level key `{key}`");
        }

        // Info & coordinates.
        assert_eq!(doc["info"]["width"], world.header.graph_width);
        assert_eq!(doc["info"]["height"], world.header.graph_height);
        assert_eq!(doc["info"]["seed"], world.header.seed);
        assert!(doc["mapCoordinates"]["lonW"].is_number());
        assert!(doc["mapCoordinates"]["lonE"].is_number());
        assert!(doc["mapCoordinates"]["lonL"].is_number());
        assert!(doc["mapCoordinates"]["lonR"].is_number());

        // Pack cells & vertices match 1:1.
        assert_eq!(
            doc["pack"]["cells"].as_array().unwrap().len(),
            world.pack.points.len()
        );
        assert_eq!(
            doc["pack"]["vertices"].as_array().unwrap().len(),
            world.pack.vertices.positions.len()
        );

        // Grid cells & vertices match 1:1.
        assert_eq!(
            doc["grid"]["cells"].as_array().unwrap().len(),
            world.grid.points.len()
        );
        assert_eq!(
            doc["grid"]["vertices"].as_array().unwrap().len(),
            world.grid.vertices.positions.len()
        );

        // 1-based sentinel placeholders match FMG exactly.
        assert_eq!(doc["pack"]["features"][0], json!(0));
        assert_eq!(doc["pack"]["burgs"][0], json!({}));
        assert_eq!(doc["pack"]["provinces"][0], json!(0));

        // BiomesData SoA arrays have equal length.
        let n_biomes = world.biomes.len();
        assert_eq!(doc["biomesData"]["i"].as_array().unwrap().len(), n_biomes);
        assert_eq!(
            doc["biomesData"]["name"].as_array().unwrap().len(),
            n_biomes
        );
        assert_eq!(
            doc["biomesData"]["color"].as_array().unwrap().len(),
            n_biomes
        );
    }

    #[test]
    fn minimal_pack_and_grid_modes_have_expected_shapes() {
        let world = load_sorvik();

        let minimal = to_json_value(&world, ExportJsonKind::Minimal);
        assert!(minimal.get("grid").is_none());
        assert!(minimal["pack"].get("cells").is_none());
        assert!(minimal["pack"]["states"].is_array());
        assert!(minimal["pack"]["burgs"].is_array());

        let pack_only = to_json_value(&world, ExportJsonKind::PackCells);
        assert!(pack_only["info"].is_object());
        assert_eq!(
            pack_only["cells"]["cells"].as_array().unwrap().len(),
            world.pack.points.len()
        );

        let grid_only = to_json_value(&world, ExportJsonKind::GridCells);
        assert!(grid_only["info"].is_object());
        assert_eq!(
            grid_only["cells"]["cells"].as_array().unwrap().len(),
            world.grid.points.len()
        );
    }

    #[test]
    fn export_json_roundtrips_to_disk() {
        let world = load_sorvik();
        let path = std::env::temp_dir().join("voronia_test_fmg_minimal.json");
        export_json(&world, ExportJsonKind::Minimal, &path).expect("write json");
        let text = std::fs::read_to_string(&path).expect("read json");
        let parsed: Value = serde_json::from_str(&text).expect("valid json");
        assert_eq!(parsed["info"]["seed"], world.header.seed);
        let _ = std::fs::remove_file(&path);
    }
}
