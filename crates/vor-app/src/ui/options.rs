use vor_core::World;

pub fn show(ui: &mut egui::Ui, world: &mut World, dirty: &mut bool) {
    ui.heading("World config");
    ui.label(format!("Seed: {}", world.header.seed));
    ui.label(format!(
        "Canvas: {:.0} x {:.0}",
        world.grid.width, world.grid.height
    ));
    ui.label(format!(
        "Cells: {} grid / {} pack",
        world.grid.points.len(),
        world.pack.points.len()
    ));

    ui.separator();
    ui.heading("Units & Scale");

    ui.horizontal(|ui| {
        ui.label("Distance scale:");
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
    });

    ui.horizontal(|ui| {
        ui.label("Height unit:");
        egui::ComboBox::from_id_salt("options_height_unit")
            .selected_text(&world.settings.height_unit)
            .show_ui(ui, |ui| {
                for unit in ["m", "ft", "fathom"] {
                    if ui
                        .selectable_value(&mut world.settings.height_unit, unit.to_string(), unit)
                        .changed()
                    {
                        *dirty = true;
                    }
                }
            });
    });

    ui.horizontal(|ui| {
        ui.label("Population rate:");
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
    });

    ui.horizontal(|ui| {
        ui.label("Urbanization:");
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
    });

    ui.separator();
    ui.heading("Catalogs");
    ui.label(format!("States: {}", world.states.len().saturating_sub(1)));
    ui.label(format!("Burgs: {}", world.burgs.len().saturating_sub(1)));
    ui.label(format!(
        "Provinces: {}",
        world.provinces.len().saturating_sub(1)
    ));
    ui.label(format!("Rivers: {}", world.rivers.len()));
    ui.label(format!(
        "Cultures: {}",
        world.cultures.len().saturating_sub(1)
    ));
    ui.label(format!(
        "Religions: {}",
        world.religions.len().saturating_sub(1)
    ));
    ui.label(format!("Markets: {}", world.markets.len()));
    ui.label(format!("Deals: {}", world.deals.len()));
}
