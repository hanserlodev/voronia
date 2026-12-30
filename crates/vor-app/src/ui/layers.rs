use vor_render::layers::LayerFlags;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Preset {
    Physical,
    HeightmapOnly,
    Biomes,
    Political,
    Cultural,
    Religions,
    Provinces,
    PlacesOfInterest,
    Goods,
    TradeAnimation,
    Military,
    Emblems,
    PureLandmass,
}

impl Preset {
    const ALL: [Preset; 13] = [
        Preset::Physical,
        Preset::HeightmapOnly,
        Preset::Biomes,
        Preset::Political,
        Preset::Cultural,
        Preset::Religions,
        Preset::Provinces,
        Preset::PlacesOfInterest,
        Preset::Goods,
        Preset::TradeAnimation,
        Preset::Military,
        Preset::Emblems,
        Preset::PureLandmass,
    ];

    fn label(&self) -> &'static str {
        match self {
            Preset::Physical => "Physical map",
            Preset::HeightmapOnly => "Heightmap",
            Preset::Biomes => "Biomes map",
            Preset::Political => "Political map",
            Preset::Cultural => "Cultural map",
            Preset::Religions => "Religions map",
            Preset::Provinces => "Provinces map",
            Preset::PlacesOfInterest => "Places of interest",
            Preset::Goods => "Goods map",
            Preset::TradeAnimation => "Trade animation",
            Preset::Military => "Military map",
            Preset::Emblems => "Emblems",
            Preset::PureLandmass => "Pure landmass",
        }
    }

    fn apply(&self, f: &mut LayerFlags) {
        *f = LayerFlags::none();
        // 1:1 with FMG getDefaultPresets() (public/modules/ui/layers.js:7-124).
        // toggleVignette/toggleMilitary/toggleEmblems have no Voronia flag
        // (vignette intentionally not ported, military/emblems deferred) — ignored.
        match self {
            Preset::Physical => {
                // FMG physical: toggleCoordinates, toggleHeight, toggleIce, toggleLakes, toggleRivers, toggleScaleBar
                f.coordinates = true;
                f.heightmap = true;
                f.ice = true;
                f.lakes = true;
                f.rivers = true;
                f.scale_bar = true;
            }
            Preset::HeightmapOnly => {
                // FMG heightmap: toggleHeight, toggleLakes, toggleRivers
                f.heightmap = true;
                f.lakes = true;
                f.rivers = true;
            }
            Preset::Biomes => {
                // FMG biomes: toggleBiomes, toggleIce, toggleLakes, toggleRivers, toggleScaleBar
                f.biomes = true;
                f.ice = true;
                f.lakes = true;
                f.rivers = true;
                f.scale_bar = true;
            }
            Preset::Political => {
                // FMG political: toggleBorders, toggleBurgIcons, toggleIce, toggleLabels, toggleLakes, toggleRivers, toggleRoutes, toggleScaleBar, toggleStates
                f.borders_state = true;
                f.burgs = true;
                f.ice = true;
                f.labels = true;
                f.lakes = true;
                f.rivers = true;
                f.routes = true;
                f.scale_bar = true;
                f.states = true;
            }
            Preset::Cultural => {
                // FMG cultural: toggleBorders, toggleBurgIcons, toggleCultures, toggleLabels, toggleLakes, toggleRivers, toggleRoutes, toggleScaleBar
                f.borders_state = true;
                f.burgs = true;
                f.cultures = true;
                f.labels = true;
                f.lakes = true;
                f.rivers = true;
                f.routes = true;
                f.scale_bar = true;
            }
            Preset::Religions => {
                // FMG religions: toggleBorders, toggleBurgIcons, toggleLabels, toggleLakes, toggleReligions, toggleRivers, toggleRoutes, toggleScaleBar
                f.borders_state = true;
                f.burgs = true;
                f.labels = true;
                f.lakes = true;
                f.religions = true;
                f.rivers = true;
                f.routes = true;
                f.scale_bar = true;
            }
            Preset::Provinces => {
                // FMG provinces: toggleBorders, toggleBurgIcons, toggleLakes, toggleProvinces, toggleRivers, toggleScaleBar
                f.borders_state = true;
                f.burgs = true;
                f.lakes = true;
                f.provinces = true;
                f.rivers = true;
                f.scale_bar = true;
            }
            Preset::PlacesOfInterest => {
                // FMG poi: toggleBorders, toggleBurgIcons, toggleHeight, toggleIce, toggleLakes, toggleMarkers, toggleRivers, toggleRoutes, toggleScaleBar
                f.borders_state = true;
                f.burgs = true;
                f.heightmap = true;
                f.ice = true;
                f.lakes = true;
                f.markers = true;
                f.rivers = true;
                f.routes = true;
                f.scale_bar = true;
            }
            Preset::Goods => {
                // FMG goods: toggleBorders, toggleBurgIcons, toggleCells, toggleGoods, toggleMarketsLayer, toggleLakes, toggleRivers, toggleRoutes, toggleScaleBar, toggleTrade
                f.borders_state = true;
                f.burgs = true;
                f.cells = true;
                f.goods = true;
                f.markets = true;
                f.lakes = true;
                f.rivers = true;
                f.routes = true;
                f.scale_bar = true;
                f.trade = true;
            }
            Preset::TradeAnimation => {
                // FMG trade: toggleBorders, toggleBurgIcons, toggleLakes, toggleRivers, toggleRoutes, toggleScaleBar, toggleStates, toggleTrade
                f.borders_state = true;
                f.burgs = true;
                f.lakes = true;
                f.rivers = true;
                f.routes = true;
                f.scale_bar = true;
                f.states = true;
                f.trade = true;
            }
            Preset::Military => {
                // FMG military: toggleBorders, toggleBurgIcons, toggleLabels, toggleLakes, toggleMilitary, toggleRivers, toggleRoutes, toggleScaleBar, toggleStates (+ vignette)
                f.borders_state = true;
                f.burgs = true;
                f.labels = true;
                f.lakes = true;
                f.military = true;
                f.rivers = true;
                f.routes = true;
                f.scale_bar = true;
                f.states = true;
            }
            Preset::Emblems => {
                // FMG emblems: toggleBorders, toggleBurgIcons, toggleIce, toggleEmblems, toggleLakes, toggleRivers, toggleRoutes, toggleScaleBar, toggleStates
                f.borders_state = true;
                f.burgs = true;
                f.emblems = true;
                f.ice = true;
                f.lakes = true;
                f.rivers = true;
                f.routes = true;
                f.scale_bar = true;
                f.states = true;
            }
            Preset::PureLandmass => {
                // FMG landmass: toggleScaleBar only
                f.scale_bar = true;
            }
        }
    }
}

fn detect_preset(f: &LayerFlags) -> Option<Preset> {
    for p in &Preset::ALL {
        let mut candidate = LayerFlags::default();
        p.apply(&mut candidate);
        if fields_match(f, &candidate) {
            return Some(*p);
        }
    }
    None
}

fn fields_match(a: &LayerFlags, b: &LayerFlags) -> bool {
    a.texture == b.texture
        && a.heightmap == b.heightmap
        && a.relief == b.relief
        && a.cells == b.cells
        && a.grid == b.grid
        && a.coordinates == b.coordinates
        && a.lakes == b.lakes
        && a.rivers == b.rivers
        && a.temperature == b.temperature
        && a.precipitation == b.precipitation
        && a.ice == b.ice
        && a.biomes == b.biomes
        && a.goods == b.goods
        && a.routes == b.routes
        && a.states == b.states
        && a.provinces == b.provinces
        && a.zones == b.zones
        && a.cultures == b.cultures
        && a.religions == b.religions
        && a.population == b.population
        && a.burgs == b.burgs
        && a.emblems == b.emblems
        && a.markets == b.markets
        && a.trade == b.trade
        && a.borders_state == b.borders_state
        && a.borders_province == b.borders_province
        && a.borders_culture == b.borders_culture
        && a.markers == b.markers
        && a.military == b.military
        && a.rulers == b.rulers
        && a.labels == b.labels
        && a.wind_rose == b.wind_rose
        && a.scale_bar == b.scale_bar
}

pub fn show(ui: &mut egui::Ui, layer_flags: &mut LayerFlags) {
    // Preset selector
    let current_preset = detect_preset(layer_flags);
    let preset_label = current_preset.map(|p| p.label()).unwrap_or("Custom");
    let mut sel = current_preset;
    ui.horizontal(|ui| {
        ui.label("Preset:");
        egui::ComboBox::from_id_salt("layer-preset")
            .selected_text(preset_label)
            .width(160.0)
            .show_ui(ui, |ui| {
                for p in &Preset::ALL {
                    let is_selected = current_preset == Some(*p);
                    if ui.selectable_label(is_selected, p.label()).clicked() {
                        sel = Some(*p);
                    }
                }
                let is_custom = current_preset.is_none();
                if ui.selectable_label(is_custom, "Custom").clicked() {
                    sel = None;
                }
            });
    });
    if let Some(p) = sel {
        if sel != current_preset {
            p.apply(layer_flags);
        }
    }

    ui.separator();

    egui::collapsing_header::CollapsingState::load_with_default_open(
        ui.ctx(),
        ui.make_persistent_id("layers-landmass"),
        true,
    )
    .show_header(ui, |ui| {
        ui.strong("Landmass");
    })
    .body(|ui| {
        egui::Grid::new("grid-layers-landmass")
            .num_columns(2)
            .spacing([12.0, 4.0])
            .show(ui, |ui| {
                checkbox(ui, layer_flags, "Texture", |f| &mut f.texture);
                checkbox(ui, layer_flags, "Heightmap", |f| &mut f.heightmap);
                ui.end_row();
                checkbox(ui, layer_flags, "Relief", |f| &mut f.relief);
                checkbox(ui, layer_flags, "Cells", |f| &mut f.cells);
                ui.end_row();
                checkbox(ui, layer_flags, "Grid", |f| &mut f.grid);
                checkbox(ui, layer_flags, "Coordinates", |f| &mut f.coordinates);
                ui.end_row();
            });
    });

    egui::collapsing_header::CollapsingState::load_with_default_open(
        ui.ctx(),
        ui.make_persistent_id("layers-water-climate"),
        true,
    )
    .show_header(ui, |ui| {
        ui.strong("Water & Climate");
    })
    .body(|ui| {
        egui::Grid::new("grid-layers-water")
            .num_columns(2)
            .spacing([12.0, 4.0])
            .show(ui, |ui| {
                checkbox(ui, layer_flags, "Lakes", |f| &mut f.lakes);
                checkbox(ui, layer_flags, "Rivers", |f| &mut f.rivers);
                ui.end_row();
                checkbox(ui, layer_flags, "Temperature", |f| &mut f.temperature);
                checkbox(ui, layer_flags, "Precipitation", |f| &mut f.precipitation);
                ui.end_row();
                checkbox(ui, layer_flags, "Ice", |f| &mut f.ice);
                ui.end_row();
            });
    });

    egui::collapsing_header::CollapsingState::load_with_default_open(
        ui.ctx(),
        ui.make_persistent_id("layers-biosphere"),
        false,
    )
    .show_header(ui, |ui| {
        ui.strong("Biosphere");
    })
    .body(|ui| {
        egui::Grid::new("grid-layers-bio")
            .num_columns(2)
            .spacing([12.0, 4.0])
            .show(ui, |ui| {
                checkbox(ui, layer_flags, "Biomes", |f| &mut f.biomes);
                checkbox(ui, layer_flags, "Goods", |f| &mut f.goods);
                ui.end_row();
                checkbox(ui, layer_flags, "Routes", |f| &mut f.routes);
                ui.end_row();
            });
    });

    egui::collapsing_header::CollapsingState::load_with_default_open(
        ui.ctx(),
        ui.make_persistent_id("layers-human-geo"),
        true,
    )
    .show_header(ui, |ui| {
        ui.strong("Human Geography");
    })
    .body(|ui| {
        egui::Grid::new("grid-layers-human")
            .num_columns(2)
            .spacing([12.0, 4.0])
            .show(ui, |ui| {
                checkbox(ui, layer_flags, "States", |f| &mut f.states);
                checkbox(ui, layer_flags, "Provinces", |f| &mut f.provinces);
                ui.end_row();
                checkbox(ui, layer_flags, "Cultures", |f| &mut f.cultures);
                checkbox(ui, layer_flags, "Religions", |f| &mut f.religions);
                ui.end_row();
                checkbox(ui, layer_flags, "Burgs", |f| &mut f.burgs);
                checkbox(ui, layer_flags, "Population", |f| &mut f.population);
                ui.end_row();
                checkbox(ui, layer_flags, "Markets", |f| &mut f.markets);
                checkbox(ui, layer_flags, "Trade", |f| &mut f.trade);
                ui.end_row();
                checkbox(ui, layer_flags, "Zones", |f| &mut f.zones);
                checkbox(ui, layer_flags, "Emblems", |f| &mut f.emblems);
                ui.end_row();
            });
    });

    egui::collapsing_header::CollapsingState::load_with_default_open(
        ui.ctx(),
        ui.make_persistent_id("layers-borders"),
        true,
    )
    .show_header(ui, |ui| {
        ui.strong("Borders");
    })
    .body(|ui| {
        egui::Grid::new("grid-layers-borders")
            .num_columns(2)
            .spacing([12.0, 4.0])
            .show(ui, |ui| {
                checkbox(ui, layer_flags, "States", |f| &mut f.borders_state);
                checkbox(ui, layer_flags, "Provinces", |f| &mut f.borders_province);
                ui.end_row();
                checkbox(ui, layer_flags, "Cultures", |f| &mut f.borders_culture);
                ui.end_row();
            });
    });

    egui::collapsing_header::CollapsingState::load_with_default_open(
        ui.ctx(),
        ui.make_persistent_id("layers-overlay"),
        false,
    )
    .show_header(ui, |ui| {
        ui.strong("Overlay");
    })
    .body(|ui| {
        egui::Grid::new("grid-layers-overlay")
            .num_columns(2)
            .spacing([12.0, 4.0])
            .show(ui, |ui| {
                checkbox(ui, layer_flags, "Labels", |f| &mut f.labels);
                checkbox(ui, layer_flags, "Markers", |f| &mut f.markers);
                ui.end_row();
                checkbox(ui, layer_flags, "Military", |f| &mut f.military);
                checkbox(ui, layer_flags, "Rulers", |f| &mut f.rulers);
                ui.end_row();
                checkbox(ui, layer_flags, "Scale bar", |f| &mut f.scale_bar);
                checkbox(ui, layer_flags, "Wind rose", |f| &mut f.wind_rose);
                ui.end_row();
            });
    });
}

fn checkbox(
    ui: &mut egui::Ui,
    flags: &mut LayerFlags,
    label: &str,
    accessor: fn(&mut LayerFlags) -> &mut bool,
) {
    ui.checkbox(accessor(flags), label);
}
