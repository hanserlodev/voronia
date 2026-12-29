pub fn show(ui: &mut egui::Ui) {
    let muted = egui::Color32::from_rgb(0x92, 0xa0, 0xa5);

    ui.horizontal(|ui| {
        ui.strong(egui::RichText::new("Voronia").size(16.0));
        ui.label(
            egui::RichText::new(concat!("v", env!("CARGO_PKG_VERSION")))
                .size(12.0)
                .color(muted),
        );
    });
    ui.label(
        egui::RichText::new("Native cartographic world generator and editor in Rust + wgpu.")
            .color(muted),
    );
    ui.add_space(4.0);
    ui.hyperlink_to(
        "github.com/hanserlodev/voronia",
        "https://github.com/hanserlodev/voronia",
    );

    ui.separator();
    ui.strong("Shortcuts");
    egui::Grid::new("about-shortcuts")
        .num_columns(2)
        .spacing([12.0, 4.0])
        .show(ui, |ui| {
            for (key, desc) in [
                ("0 / Home / F", "Fit map to view"),
                ("Arrows / Drag", "Pan camera"),
                ("Scroll / + -", "Zoom at cursor"),
                ("Right-click", "Inspect cell / trade"),
                ("Shift + Click", "Paint active brush"),
                ("M", "Toggle minimap"),
                ("Ctrl+Z / Ctrl+Y", "Undo / Redo"),
                ("Esc", "Clear brush / modals"),
            ] {
                ui.strong(key);
                ui.label(egui::RichText::new(desc).color(muted));
                ui.end_row();
            }
        });

    ui.separator();
    ui.small(
        egui::RichText::new("Based on Azgaar's Fantasy Map Generator (MIT). Built by hanserlodev.")
            .color(muted),
    );
}
