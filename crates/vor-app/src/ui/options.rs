use vor_core::World;

pub fn show(ui: &mut egui::Ui, world: &mut World, dirty: &mut bool, show_world_config: &mut bool) {
    let muted = egui::Color32::from_rgb(0x92, 0xa0, 0xa5);

    ui.strong("World");
    egui::Grid::new("world-meta-grid")
        .num_columns(2)
        .spacing([12.0, 4.0])
        .show(ui, |ui| {
            ui.label(egui::RichText::new("Seed").color(muted));
            ui.label(&world.header.seed);
            ui.end_row();

            ui.label(egui::RichText::new("Canvas").color(muted));
            ui.label(format!(
                "{:.0} × {:.0} px",
                world.grid.width, world.grid.height
            ));
            ui.end_row();

            ui.label(egui::RichText::new("Cells").color(muted));
            ui.label(format!(
                "{} grid / {} pack",
                world.grid.points.len(),
                world.pack.points.len()
            ));
            ui.end_row();
        });

    ui.add_space(4.0);
    if ui.button("Climate & Winds Configurator…").clicked() {
        *show_world_config = true;
    }

    ui.separator();
    ui.strong("Units & Scale");
    egui::Grid::new("world-units-grid")
        .num_columns(2)
        .spacing([12.0, 5.0])
        .show(ui, |ui| {
            ui.label(egui::RichText::new("Distance scale").color(muted));
            if ui
                .add(
                    egui::DragValue::new(&mut world.settings.distance_scale)
                        .range(0.05..=100.0)
                        .speed(0.1)
                        .suffix(format!(" {}/px", world.settings.distance_unit)),
                )
                .changed()
            {
                *dirty = true;
            }
            ui.end_row();

            ui.label(egui::RichText::new("Height unit").color(muted));
            egui::ComboBox::from_id_salt("options_height_unit")
                .selected_text(&world.settings.height_unit)
                .width(88.0)
                .show_ui(ui, |ui| {
                    for unit in ["m", "ft", "fathom"] {
                        if ui
                            .selectable_value(
                                &mut world.settings.height_unit,
                                unit.to_string(),
                                unit,
                            )
                            .changed()
                        {
                            *dirty = true;
                        }
                    }
                });
            ui.end_row();

            ui.label(egui::RichText::new("Population rate").color(muted));
            if ui
                .add(
                    egui::DragValue::new(&mut world.settings.population_rate)
                        .range(10.0..=10000.0)
                        .speed(50.0),
                )
                .changed()
            {
                *dirty = true;
            }
            ui.end_row();

            ui.label(egui::RichText::new("Urbanization").color(muted));
            if ui
                .add(
                    egui::DragValue::new(&mut world.settings.urbanization)
                        .range(0.05..=5.0)
                        .speed(0.05),
                )
                .changed()
            {
                *dirty = true;
            }
            ui.end_row();
        });

    ui.separator();
    ui.strong("Catalogs");
    let rows = [
        ("States", world.states.len().saturating_sub(1)),
        ("Burgs", world.burgs.len().saturating_sub(1)),
        ("Provinces", world.provinces.len().saturating_sub(1)),
        ("Rivers", world.rivers.len()),
        ("Cultures", world.cultures.len().saturating_sub(1)),
        ("Religions", world.religions.len().saturating_sub(1)),
        ("Markets", world.markets.len()),
        ("Deals", world.deals.len()),
    ];
    egui::Grid::new("world-catalogs-grid")
        .num_columns(4)
        .spacing([10.0, 4.0])
        .show(ui, |ui| {
            for pair in rows.chunks(2) {
                for &(name, count) in pair {
                    ui.label(egui::RichText::new(name).color(muted));
                    ui.strong(format!("{count}"));
                }
                ui.end_row();
            }
        });
}
