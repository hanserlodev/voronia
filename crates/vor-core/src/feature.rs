//! Features — islands, oceans and lakes (slot `[12]` of `.map`).
//!
//! Azgaar groups contiguous cells by water/land into `Feature` objects with
//! perimeter vertices for rendering. `LandGroup` and `LakeGroup` are the
//! typology used for styling.

use serde::{Deserialize, Serialize};

/// Land group typology (FMG `features.ts`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LandGroup {
    Continent,
    Island,
    Isle,
    LakeIsland,
}

/// Lake group typology.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LakeGroup {
    Freshwater,
    Salt,
    Dry,
    Sinkhole,
    Lava,
    /// FMG assigns `frozen` when the lake's temperature is < −3 °C
    /// (features.ts:356-368); styled `#cdd4e7` with no stroke.
    Frozen,
}

/// Feature kind — ocean vs island vs lake.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum FeatureType {
    #[default]
    Ocean,
    Island,
    Lake,
}

/// A geographic feature — one contiguous land or water region.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Feature {
    /// Id — index in `Pack::features`; 0 is the ocean placeholder.
    pub id: u32,
    /// `true` if land (island), `false` if water (ocean/lake).
    pub is_land: bool,
    /// `true` if the feature touches the map border.
    pub touches_border: bool,
    /// Kind (ocean/island/lake).
    pub kind: FeatureType,
    /// Land group (only for `is_land`).
    pub land_group: Option<LandGroup>,
    /// Lake group (only for `FeatureType::Lake`).
    pub lake_group: Option<LakeGroup>,
    /// Number of cells in the feature.
    pub cell_count: u32,
    /// First pack cell of the feature.
    pub first_cell: u32,
    /// Perimeter vertex ids (Voronoi vertices) for rendering.
    pub perimeter_vertices: Vec<u32>,
    /// Optional name.
    pub name: Option<String>,
    #[serde(default)]
    /// Shoreline cell ids.
    pub shoreline: Vec<u32>,
    #[serde(default)]
    /// Lake height (water level).
    pub lake_height: f32,
    #[serde(default)]
    pub inlets: Vec<u16>,
    #[serde(default)]
    /// Outlet river id if the lake drains.
    pub outlet_river: Option<u16>,
    #[serde(default)]
    pub entering_flux: f32,
    #[serde(skip)]
    /// Whether the feature polygon is closed (derived).
    pub closed: bool,
    #[serde(skip)]
    pub out_cell: Option<u32>,
}

impl Feature {
    /// Placeholder feature for slot `[0]` (ocean).
    pub fn placeholder() -> Self {
        Self {
            id: 0,
            is_land: false,
            touches_border: false,
            kind: FeatureType::Ocean,
            land_group: None,
            lake_group: None,
            cell_count: 0,
            first_cell: 0,
            perimeter_vertices: Vec::new(),
            name: None,
            shoreline: Vec::new(),
            lake_height: 0.0,
            inlets: Vec::new(),
            outlet_river: None,
            entering_flux: 0.0,
            closed: false,
            out_cell: None,
        }
    }
}
