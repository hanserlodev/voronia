use std::collections::HashMap;

use vor_core::entities::deal::DealEntityType;
use vor_core::entities::route::RouteGroup;

use crate::ui::overviews::{color_swatch, fmt_pop, focus_point, OverviewsContext};
use crate::ui::TabId;
use vor_edit::SelectedEntity;

pub fn show_economy_windows(ctx: &egui::Context, oc: &mut OverviewsContext<'_>) {
    if oc.state.show_routes {
        show_routes_window(ctx, oc);
    }
    if oc.state.show_goods {
        show_goods_window(ctx, oc);
    }
    if oc.state.show_markets {
        show_markets_window(ctx, oc);
    }
    if oc.state.show_deals {
        show_deals_window(ctx, oc);
    }
    if oc.state.show_production {
        show_production_window(ctx, oc);
    }
    if oc.state.show_compare_prices {
        show_compare_prices_window(ctx, oc);
    }
    if oc.state.show_production_chains {
        show_production_chains_window(ctx, oc);
    }
    if oc.state.selected_trade.is_some() {
        show_trade_detail_window(ctx, oc);
    }
}

fn show_routes_window(ctx: &egui::Context, oc: &mut OverviewsContext<'_>) {
    let mut open = oc.state.show_routes;
    egui::Window::new("Routes Overview")
        .open(&mut open)
        .resizable(true)
        .default_size([660.0, 400.0])
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Group:");
                ui.selectable_value(&mut oc.state.routes_group_filter, 0, "All");
                ui.selectable_value(&mut oc.state.routes_group_filter, 1, "Roads");
                ui.selectable_value(&mut oc.state.routes_group_filter, 2, "Trails");
                ui.selectable_value(&mut oc.state.routes_group_filter, 3, "Searoutes");
            });
            ui.separator();

            let dist = oc.world.settings.distance_scale;
            let grp_filter = oc.state.routes_group_filter;

            struct Row {
                id: u32,
                group: RouteGroup,
                length_km: f32,
                points: usize,
                feature: u32,
                pos: [f32; 2],
            }

            let mut rows: Vec<Row> = oc
                .world
                .routes
                .iter()
                .filter(|r| match grp_filter {
                    1 => r.group == RouteGroup::Roads,
                    2 => r.group == RouteGroup::Trails,
                    3 => r.group == RouteGroup::Searoutes,
                    _ => true,
                })
                .map(|r| {
                    let mid = r
                        .points
                        .get(r.points.len() / 2)
                        .map(|p| [p[0], p[1]])
                        .unwrap_or([0.0, 0.0]);
                    Row {
                        id: r.id,
                        group: r.group,
                        length_km: r.length * dist,
                        points: r.points.len(),
                        feature: r.feature,
                        pos: mid,
                    }
                })
                .collect();

            let asc = oc.state.routes_sort.asc;
            rows.sort_by(|a, b| {
                let ord = match oc.state.routes_sort.col {
                    0 => a.id.cmp(&b.id),
                    1 => format!("{:?}", a.group).cmp(&format!("{:?}", b.group)),
                    2 => a.length_km.total_cmp(&b.length_km),
                    3 => a.points.cmp(&b.points),
                    4 => a.feature.cmp(&b.feature),
                    _ => a.id.cmp(&b.id),
                };
                if asc {
                    ord
                } else {
                    ord.reverse()
                }
            });

            let total = rows.len();
            let total_km: f32 = rows.iter().map(|r| r.length_km).sum();
            let mut to_remove: Option<u32> = None;

            egui::ScrollArea::both().max_height(310.0).show(ui, |ui| {
                egui::Grid::new("routes_overview_grid")
                    .striped(true)
                    .spacing([12.0, 4.0])
                    .show(ui, |ui| {
                        oc.state.routes_sort.header(ui, 0, "Route #");
                        oc.state.routes_sort.header(ui, 1, "Group");
                        oc.state.routes_sort.header(ui, 2, "Length km");
                        oc.state.routes_sort.header(ui, 3, "Points");
                        oc.state.routes_sort.header(ui, 4, "Feature");
                        ui.label("Actions");
                        ui.end_row();

                        for r in rows.iter().take(250) {
                            ui.label(format!("#{}", r.id));
                            ui.label(format!("{:?}", r.group));
                            ui.label(format!("{:.0}", r.length_km));
                            ui.label(r.points.to_string());
                            ui.label(format!("#{}", r.feature));
                            ui.horizontal(|ui| {
                                if ui.small_button("⌖").clicked() {
                                    focus_point(oc.camera, r.pos);
                                }
                                if ui.small_button("✕").clicked() {
                                    to_remove = Some(r.id);
                                }
                            });
                            ui.end_row();
                        }
                    });
            });

            if let Some(id) = to_remove {
                oc.world.routes.retain(|r| r.id != id);
                *oc.dirty = true;
            }

            ui.separator();
            ui.horizontal(|ui| {
                ui.label(format!("Routes: {total} (showing max 250)"));
                ui.separator();
                ui.label(format!("Total length: {total_km:.0} km"));
            });
        });
    oc.state.show_routes = open;
}

fn show_goods_window(ctx: &egui::Context, oc: &mut OverviewsContext<'_>) {
    let mut open = oc.state.show_goods;
    egui::Window::new("Goods Editor")
        .open(&mut open)
        .resizable(true)
        .default_size([760.0, 440.0])
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Filter:");
                ui.text_edit_singleline(&mut oc.state.goods_filter);
                if ui.small_button("Show all").clicked() {
                    for g in &mut oc.world.goods {
                        if g.id > 0 && !g.removed {
                            g.visible = true;
                        }
                    }
                    *oc.dirty = true;
                }
                if ui.small_button("Hide all").clicked() {
                    for g in &mut oc.world.goods {
                        g.visible = false;
                    }
                    *oc.dirty = true;
                }
            });
            ui.separator();

            let filter = oc.state.goods_filter.to_lowercase();

            // Count bonus cells and total burg production per good
            let mut bonus_cells: HashMap<u16, u32> = HashMap::new();
            for &gid in &oc.world.pack.cells.good {
                if gid > 0 {
                    *bonus_cells.entry(gid).or_insert(0) += 1;
                }
            }
            let mut produced_units: HashMap<u16, f32> = HashMap::new();
            for b in oc.world.burgs.iter().filter(|b| b.id > 0 && !b.removed) {
                for p in &b.production {
                    *produced_units.entry(p.good_id).or_insert(0.0) += p.units;
                }
            }

            struct Row {
                id: u16,
                visible: bool,
                color: String,
                name: String,
                unit: String,
                value: f32,
                recipes: usize,
                cells: u32,
                produced: f32,
                tags: String,
            }

            let mut rows: Vec<Row> = oc
                .world
                .goods
                .iter()
                .filter(|g| g.id > 0 && !g.removed)
                .filter(|g| {
                    filter.is_empty()
                        || g.name.to_lowercase().contains(&filter)
                        || g.tags.iter().any(|t| t.to_lowercase().contains(&filter))
                })
                .map(|g| Row {
                    id: g.id,
                    visible: g.visible,
                    color: g.color.clone(),
                    name: g.name.clone(),
                    unit: g.unit.clone(),
                    value: g.value,
                    recipes: g.recipes.len(),
                    cells: bonus_cells.get(&g.id).copied().unwrap_or(0),
                    produced: produced_units.get(&g.id).copied().unwrap_or(0.0),
                    tags: g.tags.join(", "),
                })
                .collect();

            let asc = oc.state.goods_sort.asc;
            rows.sort_by(|a, b| {
                let ord = match oc.state.goods_sort.col {
                    0 => a.name.cmp(&b.name),
                    1 => a.value.total_cmp(&b.value),
                    2 => a.recipes.cmp(&b.recipes),
                    3 => a.cells.cmp(&b.cells),
                    4 => a.produced.total_cmp(&b.produced),
                    _ => a.id.cmp(&b.id),
                };
                if asc {
                    ord
                } else {
                    ord.reverse()
                }
            });

            let total = rows.len();
            let visible_count = rows.iter().filter(|r| r.visible).count();
            let mut toggle_vis: Option<(u16, bool)> = None;
            let mut set_val: Option<(u16, f32)> = None;

            egui::ScrollArea::both().max_height(340.0).show(ui, |ui| {
                egui::Grid::new("goods_editor_grid")
                    .striped(true)
                    .spacing([10.0, 4.0])
                    .show(ui, |ui| {
                        ui.label("Vis");
                        ui.label("");
                        oc.state.goods_sort.header(ui, 0, "Good");
                        oc.state.goods_sort.header(ui, 1, "Base Value");
                        ui.label("Unit");
                        oc.state.goods_sort.header(ui, 2, "Recipes");
                        oc.state.goods_sort.header(ui, 3, "Bonus Cells");
                        oc.state.goods_sort.header(ui, 4, "Burg Prod");
                        ui.label("Tags");
                        ui.end_row();

                        for r in &rows {
                            let mut vis = r.visible;
                            if ui.checkbox(&mut vis, "").changed() {
                                toggle_vis = Some((r.id, vis));
                            }
                            color_swatch(ui, &r.color);
                            ui.label(&r.name);
                            let mut val = r.value;
                            if ui
                                .add(
                                    egui::DragValue::new(&mut val)
                                        .range(0.1..=1000.0)
                                        .speed(0.5),
                                )
                                .changed()
                            {
                                set_val = Some((r.id, val));
                            }
                            ui.label(&r.unit);
                            ui.label(r.recipes.to_string());
                            ui.label(r.cells.to_string());
                            ui.label(format!("{:.1}", r.produced));
                            ui.label(&r.tags);
                            ui.end_row();
                        }
                    });
            });

            if let Some((id, vis)) = toggle_vis {
                if let Some(g) = oc.world.goods.iter_mut().find(|g| g.id == id) {
                    g.visible = vis;
                    *oc.dirty = true;
                }
            }
            if let Some((id, val)) = set_val {
                if let Some(g) = oc.world.goods.iter_mut().find(|g| g.id == id) {
                    g.value = val;
                    *oc.dirty = true;
                }
            }

            ui.separator();
            ui.label(format!("Goods: {total} · Visible on map: {visible_count}"));
        });
    oc.state.show_goods = open;
}

fn show_markets_window(ctx: &egui::Context, oc: &mut OverviewsContext<'_>) {
    let mut open = oc.state.show_markets;
    egui::Window::new("Markets Overview")
        .open(&mut open)
        .resizable(true)
        .default_size([760.0, 440.0])
        .show(ctx, |ui| {
            let mut cells_by_m: HashMap<u16, u32> = HashMap::new();
            for &mid in &oc.world.pack.cells.market {
                if mid > 0 {
                    *cells_by_m.entry(mid).or_insert(0) += 1;
                }
            }
            let mut deals_by_m: HashMap<u16, u32> = HashMap::new();
            for d in &oc.world.deals {
                if d.seller_type == DealEntityType::Market {
                    *deals_by_m.entry(d.seller as u16).or_insert(0) += 1;
                }
                if d.buyer_type == DealEntityType::Market {
                    *deals_by_m.entry(d.buyer as u16).or_insert(0) += 1;
                }
            }
            let burgs_by_id: HashMap<u16, (String, [f32; 2])> = oc
                .world
                .burgs
                .iter()
                .map(|b| (b.id, (b.name.clone(), b.position)))
                .collect();

            struct Row {
                id: u16,
                color: String,
                name: String,
                burg_id: u16,
                burg_name: String,
                cells: u32,
                goods_n: usize,
                total_stock: f32,
                deals: u32,
                pos: [f32; 2],
            }

            let rows: Vec<Row> = oc
                .world
                .markets
                .iter()
                .filter(|m| m.id > 0 && !m.removed)
                .map(|m| {
                    let (bname, bpos) = burgs_by_id
                        .get(&m.center_burg_id)
                        .cloned()
                        .unwrap_or_else(|| ("—".into(), [0.0, 0.0]));
                    let stock: f32 = m.goods.values().map(|g| g.stock).sum();
                    Row {
                        id: m.id,
                        color: m.color.clone(),
                        name: if m.name.is_empty() {
                            format!("{bname} Market")
                        } else {
                            m.name.clone()
                        },
                        burg_id: m.center_burg_id,
                        burg_name: bname,
                        cells: cells_by_m.get(&m.id).copied().unwrap_or(0),
                        goods_n: m.goods.len(),
                        total_stock: stock,
                        deals: deals_by_m.get(&m.id).copied().unwrap_or(0),
                        pos: bpos,
                    }
                })
                .collect();

            egui::ScrollArea::both().max_height(220.0).show(ui, |ui| {
                egui::Grid::new("markets_overview_grid")
                    .striped(true)
                    .spacing([10.0, 4.0])
                    .show(ui, |ui| {
                        ui.label("");
                        ui.strong("Market");
                        ui.strong("Center Burg");
                        ui.strong("Cells");
                        ui.strong("Goods");
                        ui.strong("Total Stock");
                        ui.strong("Deals");
                        ui.strong("Actions");
                        ui.end_row();

                        for r in &rows {
                            color_swatch(ui, &r.color);
                            let selected = oc.state.selected_market_id == Some(r.id);
                            if ui.selectable_label(selected, &r.name).clicked() {
                                oc.state.selected_market_id = Some(r.id);
                                focus_point(oc.camera, r.pos);
                            }
                            if ui.link(&r.burg_name).clicked() {
                                focus_point(oc.camera, r.pos);
                                oc.edit_buffer.selected_entity_id =
                                    Some(SelectedEntity::Burg(r.burg_id));
                                oc.edit_buffer.load_entity(oc.world);
                                *oc.active_tab = TabId::Info;
                            }
                            ui.label(r.cells.to_string());
                            ui.label(r.goods_n.to_string());
                            ui.label(format!("{:.0}", r.total_stock));
                            ui.label(r.deals.to_string());
                            if ui.small_button("⌖").clicked() {
                                focus_point(oc.camera, r.pos);
                            }
                            ui.end_row();
                        }
                    });
            });

            if let Some(sel_id) = oc.state.selected_market_id {
                if let Some(m) = oc.world.markets.iter().find(|m| m.id == sel_id) {
                    ui.separator();
                    ui.heading(format!("Market #{} Stock & Prices", m.id));
                    let good_names: HashMap<u16, (String, String)> = oc
                        .world
                        .goods
                        .iter()
                        .map(|g| (g.id, (g.name.clone(), g.color.clone())))
                        .collect();
                    egui::ScrollArea::vertical()
                        .id_salt("market_detail_scroll")
                        .max_height(150.0)
                        .show(ui, |ui| {
                            egui::Grid::new("market_detail_grid")
                                .striped(true)
                                .spacing([12.0, 3.0])
                                .show(ui, |ui| {
                                    ui.label("");
                                    ui.strong("Good");
                                    ui.strong("Stock");
                                    ui.strong("Price");
                                    ui.end_row();

                                    for (gid_str, mg) in &m.goods {
                                        let gid = gid_str.parse::<u16>().unwrap_or(0);
                                        let (gname, gcol) =
                                            good_names.get(&gid).cloned().unwrap_or_else(|| {
                                                (format!("#{gid}"), "#888888".into())
                                            });
                                        color_swatch(ui, &gcol);
                                        ui.label(gname);
                                        ui.label(format!("{:.1}", mg.stock));
                                        ui.label(format!("{:.2}", mg.price));
                                        ui.end_row();
                                    }
                                });
                        });
                }
            }

            ui.separator();
            ui.label(format!("Markets: {}", rows.len()));
        });
    oc.state.show_markets = open;
}

fn show_deals_window(ctx: &egui::Context, oc: &mut OverviewsContext<'_>) {
    let mut open = oc.state.show_deals;
    egui::Window::new("Trade Deals Overview")
        .open(&mut open)
        .resizable(true)
        .default_size([780.0, 420.0])
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Type:");
                ui.selectable_value(&mut oc.state.deals_type_filter, 0, "All");
                ui.selectable_value(&mut oc.state.deals_type_filter, 1, "Market ↔ Market");
                ui.selectable_value(&mut oc.state.deals_type_filter, 2, "Burg ↔ Market");
                ui.label("Good:");
                ui.text_edit_singleline(&mut oc.state.deals_filter);
            });
            ui.separator();

            let filter = oc.state.deals_filter.to_lowercase();
            let tfilter = oc.state.deals_type_filter;

            let goods_map: HashMap<u16, (String, String)> = oc
                .world
                .goods
                .iter()
                .map(|g| (g.id, (g.name.clone(), g.color.clone())))
                .collect();
            let burgs_map: HashMap<u32, String> = oc
                .world
                .burgs
                .iter()
                .map(|b| (b.id as u32, b.name.clone()))
                .collect();
            let markets_map: HashMap<u32, String> = oc
                .world
                .markets
                .iter()
                .map(|m| {
                    let name = if m.name.is_empty() {
                        format!("Market #{}", m.id)
                    } else {
                        m.name.clone()
                    };
                    (m.id as u32, name)
                })
                .collect();

            let resolve_entity = |kind: DealEntityType, id: u32| -> String {
                match kind {
                    DealEntityType::Burg => burgs_map
                        .get(&id)
                        .cloned()
                        .unwrap_or_else(|| format!("Burg #{id}")),
                    DealEntityType::Market => markets_map
                        .get(&id)
                        .cloned()
                        .unwrap_or_else(|| format!("Market #{id}")),
                    DealEntityType::State => format!("State #{id}"),
                }
            };

            struct Row {
                id: u32,
                good_name: String,
                good_color: String,
                seller: String,
                buyer: String,
                units: f32,
                price: f32,
                total: f32,
                tax: f32,
            }

            let mut rows: Vec<Row> = oc
                .world
                .deals
                .iter()
                .filter(|d| match tfilter {
                    1 => {
                        d.seller_type == DealEntityType::Market
                            && d.buyer_type == DealEntityType::Market
                    }
                    2 => {
                        d.seller_type == DealEntityType::Burg
                            || d.buyer_type == DealEntityType::Burg
                    }
                    _ => true,
                })
                .filter_map(|d| {
                    let (gname, gcol) = goods_map
                        .get(&d.good)
                        .cloned()
                        .unwrap_or_else(|| (format!("Good #{}", d.good), "#888888".into()));
                    if !filter.is_empty() && !gname.to_lowercase().contains(&filter) {
                        return None;
                    }
                    Some(Row {
                        id: d.id,
                        good_name: gname,
                        good_color: gcol,
                        seller: resolve_entity(d.seller_type, d.seller),
                        buyer: resolve_entity(d.buyer_type, d.buyer),
                        units: d.units,
                        price: d.price,
                        total: d.units * d.price,
                        tax: d.tax,
                    })
                })
                .collect();

            let asc = oc.state.deals_sort.asc;
            rows.sort_by(|a, b| {
                let ord = match oc.state.deals_sort.col {
                    0 => a.good_name.cmp(&b.good_name),
                    1 => a.seller.cmp(&b.seller),
                    2 => a.buyer.cmp(&b.buyer),
                    3 => a.units.total_cmp(&b.units),
                    4 => a.price.total_cmp(&b.price),
                    5 => a.total.total_cmp(&b.total),
                    6 => a.tax.total_cmp(&b.tax),
                    _ => a.id.cmp(&b.id),
                };
                if asc {
                    ord
                } else {
                    ord.reverse()
                }
            });

            let total_deals = rows.len();
            let total_val: f32 = rows.iter().map(|r| r.total).sum();
            let total_tax: f32 = rows.iter().map(|r| r.tax).sum();

            egui::ScrollArea::both().max_height(320.0).show(ui, |ui| {
                egui::Grid::new("deals_overview_grid")
                    .striped(true)
                    .spacing([10.0, 4.0])
                    .show(ui, |ui| {
                        ui.label("");
                        oc.state.deals_sort.header(ui, 0, "Good");
                        oc.state.deals_sort.header(ui, 1, "Seller");
                        oc.state.deals_sort.header(ui, 2, "Buyer");
                        oc.state.deals_sort.header(ui, 3, "Units");
                        oc.state.deals_sort.header(ui, 4, "Price");
                        oc.state.deals_sort.header(ui, 5, "Value");
                        oc.state.deals_sort.header(ui, 6, "Tax");
                        ui.end_row();

                        for r in rows.iter().take(250) {
                            color_swatch(ui, &r.good_color);
                            ui.label(&r.good_name);
                            ui.label(&r.seller);
                            ui.label(&r.buyer);
                            ui.label(format!("{:.1}", r.units));
                            ui.label(format!("{:.2}", r.price));
                            ui.label(format!("{:.1}", r.total));
                            ui.label(format!("{:.1}", r.tax));
                            ui.end_row();
                        }
                    });
            });

            ui.separator();
            ui.horizontal(|ui| {
                ui.label(format!("Deals: {total_deals} (showing max 250)"));
                ui.separator();
                ui.label(format!("Total Volume: {total_val:.0}"));
                ui.separator();
                ui.label(format!("Total Tax: {total_tax:.0}"));
            });
        });
    oc.state.show_deals = open;
}

fn show_production_window(ctx: &egui::Context, oc: &mut OverviewsContext<'_>) {
    let mut open = oc.state.show_production;
    egui::Window::new("Production Overview")
        .open(&mut open)
        .resizable(true)
        .default_size([780.0, 420.0])
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Filter burg:");
                ui.text_edit_singleline(&mut oc.state.production_filter);
            });
            ui.separator();

            let pop_rate = oc.world.settings.population_rate;
            let filter = oc.state.production_filter.to_lowercase();
            let state_names: HashMap<u16, String> = oc
                .world
                .states
                .iter()
                .map(|s| (s.id, s.name.clone()))
                .collect();
            let good_names: HashMap<u16, String> = oc
                .world
                .goods
                .iter()
                .map(|g| (g.id, g.name.clone()))
                .collect();

            struct Row {
                id: u16,
                name: String,
                state_name: String,
                pop: f32,
                product: f32,
                treasury: f32,
                top_goods: String,
                pos: [f32; 2],
            }

            let mut rows: Vec<Row> = oc
                .world
                .burgs
                .iter()
                .filter(|b| b.id > 0 && !b.removed && !b.production.is_empty())
                .filter(|b| filter.is_empty() || b.name.to_lowercase().contains(&filter))
                .map(|b| {
                    let mut prods = b.production.clone();
                    prods.sort_by(|a, b| b.units.total_cmp(&a.units));
                    let summary = prods
                        .iter()
                        .take(3)
                        .map(|p| {
                            let gn = good_names
                                .get(&p.good_id)
                                .map(|s| s.as_str())
                                .unwrap_or("?");
                            format!("{gn} ({:.1})", p.units)
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    Row {
                        id: b.id,
                        name: b.name.clone(),
                        state_name: state_names
                            .get(&b.state)
                            .cloned()
                            .unwrap_or_else(|| "—".into()),
                        pop: b.population * pop_rate,
                        product: b.product,
                        treasury: b.treasury,
                        top_goods: summary,
                        pos: b.position,
                    }
                })
                .collect();

            let asc = oc.state.production_sort.asc;
            rows.sort_by(|a, b| {
                let ord = match oc.state.production_sort.col {
                    0 => a.name.cmp(&b.name),
                    1 => a.state_name.cmp(&b.state_name),
                    2 => a.pop.total_cmp(&b.pop),
                    3 => a.product.total_cmp(&b.product),
                    4 => a.treasury.total_cmp(&b.treasury),
                    _ => b.product.total_cmp(&a.product),
                };
                if asc {
                    ord
                } else {
                    ord.reverse()
                }
            });

            let total = rows.len();
            let total_prod: f32 = rows.iter().map(|r| r.product).sum();

            egui::ScrollArea::both().max_height(320.0).show(ui, |ui| {
                egui::Grid::new("production_overview_grid")
                    .striped(true)
                    .spacing([10.0, 4.0])
                    .show(ui, |ui| {
                        oc.state.production_sort.header(ui, 0, "Burg");
                        oc.state.production_sort.header(ui, 1, "State");
                        oc.state.production_sort.header(ui, 2, "Pop");
                        oc.state.production_sort.header(ui, 3, "Gross Product");
                        oc.state.production_sort.header(ui, 4, "Treasury");
                        ui.strong("Top Produced Goods");
                        ui.end_row();

                        for r in rows.iter().take(250) {
                            if ui.link(&r.name).clicked() {
                                focus_point(oc.camera, r.pos);
                                oc.edit_buffer.selected_entity_id =
                                    Some(SelectedEntity::Burg(r.id));
                                oc.edit_buffer.load_entity(oc.world);
                                *oc.active_tab = TabId::Info;
                            }
                            ui.label(&r.state_name);
                            ui.label(fmt_pop(r.pop));
                            ui.label(format!("{:.1}", r.product));
                            ui.label(format!("{:.1}", r.treasury));
                            ui.label(&r.top_goods);
                            ui.end_row();
                        }
                    });
            });

            ui.separator();
            ui.horizontal(|ui| {
                ui.label(format!("Producing burgs: {total}"));
                ui.separator();
                ui.label(format!("Total Gross Product: {total_prod:.0}"));
            });
        });
    oc.state.show_production = open;
}

fn show_compare_prices_window(ctx: &egui::Context, oc: &mut OverviewsContext<'_>) {
    let mut open = oc.state.show_compare_prices;
    egui::Window::new("Compare Market Prices")
        .open(&mut open)
        .resizable(true)
        .default_size([780.0, 420.0])
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Filter good:");
                ui.text_edit_singleline(&mut oc.state.prices_filter);
            });
            ui.separator();

            let active_markets: Vec<&vor_core::entities::market::Market> = oc
                .world
                .markets
                .iter()
                .filter(|m| m.id > 0 && !m.removed)
                .take(12)
                .collect();
            if active_markets.is_empty() {
                ui.label("No markets in this world.");
                return;
            }
            let filter = oc.state.prices_filter.to_lowercase();

            egui::ScrollArea::both().max_height(340.0).show(ui, |ui| {
                egui::Grid::new("compare_prices_grid")
                    .striped(true)
                    .spacing([8.0, 4.0])
                    .show(ui, |ui| {
                        ui.label("");
                        ui.strong("Good");
                        ui.strong("Base");
                        for m in &active_markets {
                            let label: String = if m.name.is_empty() {
                                format!("M#{}", m.id)
                            } else {
                                m.name.chars().take(8).collect()
                            };
                            ui.strong(label).on_hover_text(&m.name);
                        }
                        ui.end_row();

                        for g in oc
                            .world
                            .goods
                            .iter()
                            .filter(|g| g.id > 0 && !g.removed)
                            .filter(|g| {
                                filter.is_empty() || g.name.to_lowercase().contains(&filter)
                            })
                        {
                            color_swatch(ui, &g.color);
                            ui.label(&g.name);
                            ui.label(format!("{:.1}", g.value));
                            let gid_key = g.id.to_string();
                            for m in &active_markets {
                                if let Some(mg) = m.goods.get(&gid_key) {
                                    let ratio = if g.value > 0.0 {
                                        mg.price / g.value
                                    } else {
                                        1.0
                                    };
                                    let col = if ratio < 0.85 {
                                        egui::Color32::from_rgb(100, 210, 120)
                                    } else if ratio > 1.25 {
                                        egui::Color32::from_rgb(235, 100, 100)
                                    } else {
                                        egui::Color32::LIGHT_GRAY
                                    };
                                    ui.colored_label(col, format!("{:.1}", mg.price))
                                        .on_hover_text(format!("Stock: {:.1}", mg.stock));
                                } else {
                                    ui.label("—");
                                }
                            }
                            ui.end_row();
                        }
                    });
            });
        });
    oc.state.show_compare_prices = open;
}

fn show_production_chains_window(ctx: &egui::Context, oc: &mut OverviewsContext<'_>) {
    let mut open = oc.state.show_production_chains;
    egui::Window::new("Production Chains")
        .open(&mut open)
        .resizable(true)
        .default_size([620.0, 420.0])
        .show(ctx, |ui| {
            let goods: Vec<&vor_core::entities::good::Good> = oc
                .world
                .goods
                .iter()
                .filter(|g| g.id > 0 && !g.removed)
                .collect();
            if goods.is_empty() {
                ui.label("No goods loaded.");
                return;
            }
            if oc.state.selected_chain_good_id == 0 {
                oc.state.selected_chain_good_id = goods[0].id;
            }

            ui.columns(2, |cols| {
                egui::ScrollArea::vertical()
                    .id_salt("chains_good_list")
                    .max_height(360.0)
                    .show(&mut cols[0], |ui| {
                        for g in &goods {
                            let sel = oc.state.selected_chain_good_id == g.id;
                            ui.horizontal(|ui| {
                                color_swatch(ui, &g.color);
                                if ui.selectable_label(sel, &g.name).clicked() {
                                    oc.state.selected_chain_good_id = g.id;
                                }
                            });
                        }
                    });

                let sel_id = oc.state.selected_chain_good_id;
                if let Some(g) = goods.iter().find(|g| g.id == sel_id) {
                    cols[1].heading(&g.name);
                    cols[1].label(format!(
                        "Base value: {:.1} · Unit: {} · Tags: {}",
                        g.value,
                        g.unit,
                        g.tags.join(", ")
                    ));
                    cols[1].separator();
                    cols[1].strong("Recipe Inputs:");
                    if g.recipes.is_empty() {
                        cols[1].label("  (raw resource — harvested from biomes/cells)");
                    } else {
                        for (ri, rec) in g.recipes.iter().enumerate() {
                            cols[1].label(format!("Recipe #{}:", ri + 1));
                            for (ing_str, &amt) in rec {
                                let ing_id = ing_str.parse::<u16>().unwrap_or(0);
                                let ing_name = goods
                                    .iter()
                                    .find(|x| x.id == ing_id)
                                    .map(|x| x.name.as_str())
                                    .unwrap_or("?");
                                if cols[1].link(format!("  • {ing_name} × {amt:.2}")).clicked() {
                                    oc.state.selected_chain_good_id = ing_id;
                                }
                            }
                        }
                    }

                    cols[1].separator();
                    cols[1].strong("Used In:");
                    let sel_key = sel_id.to_string();
                    let consumers: Vec<(u16, String)> = goods
                        .iter()
                        .filter(|other| other.recipes.iter().any(|r| r.contains_key(&sel_key)))
                        .map(|other| (other.id, other.name.clone()))
                        .collect();
                    if consumers.is_empty() {
                        cols[1].label("  (final consumer good)");
                    } else {
                        for (cid, cname) in consumers {
                            if cols[1].link(format!("  → {cname}")).clicked() {
                                oc.state.selected_chain_good_id = cid;
                            }
                        }
                    }
                }
            });
        });
    oc.state.show_production_chains = open;
}

fn show_trade_detail_window(ctx: &egui::Context, oc: &mut OverviewsContext<'_>) {
    let Some(info) = oc.state.selected_trade.clone() else {
        return;
    };
    let mut open = true;
    egui::Window::new("Trade Shipment Details")
        .open(&mut open)
        .resizable(false)
        .default_size([320.0, 180.0])
        .show(ctx, |ui| {
            let from_b = oc.world.burgs.iter().find(|b| b.id == info.from_burg);
            let to_b = oc.world.burgs.iter().find(|b| b.id == info.to_burg);
            let good = oc.world.goods.iter().find(|g| g.id == info.good_id);

            ui.horizontal(|ui| {
                if let Some(g) = good {
                    color_swatch(ui, &g.color);
                    ui.heading(&g.name);
                } else {
                    ui.heading(format!("Good #{}", info.good_id));
                }
                ui.label(if info.is_sea { "(Ship)" } else { "(Wagon)" });
            });
            ui.separator();
            ui.horizontal(|ui| {
                ui.label("From:");
                if let Some(b) = from_b {
                    let pos = b.position;
                    let bid = b.id;
                    if ui.link(&b.name).clicked() {
                        focus_point(oc.camera, pos);
                        oc.edit_buffer.selected_entity_id = Some(SelectedEntity::Burg(bid));
                        oc.edit_buffer.load_entity(oc.world);
                        *oc.active_tab = TabId::Info;
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label("To:");
                if let Some(b) = to_b {
                    let pos = b.position;
                    let bid = b.id;
                    if ui.link(&b.name).clicked() {
                        focus_point(oc.camera, pos);
                        oc.edit_buffer.selected_entity_id = Some(SelectedEntity::Burg(bid));
                        oc.edit_buffer.load_entity(oc.world);
                        *oc.active_tab = TabId::Info;
                    }
                }
            });
            ui.label(format!(
                "Volume: {:.1} units · Value: {:.1} · Tax: {:.1}",
                info.units, info.total_value, info.total_tax
            ));
        });
    if !open {
        oc.state.selected_trade = None;
    }
}
