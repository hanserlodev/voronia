mod about;
mod economy_overviews;
mod emblems;
mod info;
mod layers;
pub mod military;
mod modals;
mod options;
pub mod overviews;
pub mod style;
mod tools;
mod world_tools;

pub use about::show as about_tab;
pub use emblems::{
    draw_emblems_overlay, show_emblems_editor_window, EmblemTextureCache, EmblemsEditorState,
};
pub use info::show as info_tab;
pub use layers::show as layers_tab;
pub use military::draw_military_overlay;
pub use modals::{
    export_modal, load_modal, new_map_modal, save_modal, welcome_modal, NewMapForm, WelcomeAction,
};
pub use options::show as options_tab;
pub use overviews::{show_all as overviews_windows, OverviewsContext, OverviewsState};
pub use style::show as style_tab;
pub use tools::{show as tools_tab, BrushMode, ToolState, ToolsContext};
pub use world_tools::show_world_tools_windows;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabId {
    Layers,
    Info,
    Tools,
    Options,
    Style,
    About,
}

impl TabId {
    pub const ALL: [TabId; 6] = [
        TabId::Layers,
        TabId::Info,
        TabId::Tools,
        TabId::Options,
        TabId::Style,
        TabId::About,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            TabId::Layers => "Layers",
            TabId::Info => "Inspect",
            TabId::Tools => "Tools",
            TabId::Options => "World",
            TabId::Style => "Style",
            TabId::About => "About",
        }
    }
}

/// Applies Voronia's maritime sea-chart workbench theme:
/// - Chart Slate `#1E2426` panels, Drafting Well `#151A1C` inputs/tables
/// - Engraved Line `#323C40` 1px borders with crisp 2-3px drafting corners
/// - Prussian Sea `#3B7A9E` hydrographic accent, Seafoam Ink `#E4EAEB` text
pub fn apply_voronia_theme(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(6.0, 5.0);
    style.spacing.button_padding = egui::vec2(8.0, 4.0);
    style.spacing.window_margin = egui::Margin::same(10.0);
    style.spacing.indent = 12.0;

    let mut v = egui::Visuals::dark();
    let well = egui::Color32::from_rgb(0x15, 0x1a, 0x1c);
    let panel = egui::Color32::from_rgb(0x1e, 0x24, 0x26);
    let control = egui::Color32::from_rgb(0x26, 0x2e, 0x31);
    let hover = egui::Color32::from_rgb(0x2f, 0x3a, 0x3e);
    let active = egui::Color32::from_rgb(0x2b, 0x52, 0x69);
    let line = egui::Color32::from_rgb(0x32, 0x3c, 0x40);
    let prussian = egui::Color32::from_rgb(0x3b, 0x7a, 0x9e);
    let prussian_fill = egui::Color32::from_rgb(0x28, 0x56, 0x72);
    let ink = egui::Color32::from_rgb(0xe4, 0xea, 0xeb);
    let ink_soft = egui::Color32::from_rgb(0xc8, 0xd3, 0xd7);

    v.panel_fill = panel;
    v.window_fill = panel;
    v.faint_bg_color = well;
    v.extreme_bg_color = well;
    v.window_rounding = egui::Rounding::same(3.0);
    v.window_stroke = egui::Stroke::new(1.0_f32, line);
    v.window_shadow = egui::epaint::Shadow {
        offset: egui::vec2(0.0, 3.0),
        blur: 10.0,
        spread: 0.0,
        color: egui::Color32::from_black_alpha(95),
    };
    v.menu_rounding = egui::Rounding::same(3.0);
    v.override_text_color = None;

    v.selection.bg_fill = prussian_fill;
    v.selection.stroke = egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(0xf2, 0xf7, 0xf9));
    v.hyperlink_color = egui::Color32::from_rgb(0x6e, 0xb2, 0xd4);

    v.widgets.noninteractive.bg_fill = panel;
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, line);
    v.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, ink_soft);
    v.widgets.noninteractive.rounding = egui::Rounding::same(2.0);

    v.widgets.inactive.bg_fill = control;
    v.widgets.inactive.weak_bg_fill = control;
    v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, line);
    v.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, ink);
    v.widgets.inactive.rounding = egui::Rounding::same(2.0);

    v.widgets.hovered.bg_fill = hover;
    v.widgets.hovered.weak_bg_fill = hover;
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, prussian);
    v.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, egui::Color32::WHITE);
    v.widgets.hovered.rounding = egui::Rounding::same(2.0);

    v.widgets.active.bg_fill = active;
    v.widgets.active.weak_bg_fill = active;
    v.widgets.active.bg_stroke = egui::Stroke::new(1.2_f32, prussian);
    v.widgets.active.fg_stroke = egui::Stroke::new(1.2_f32, egui::Color32::WHITE);
    v.widgets.active.rounding = egui::Rounding::same(2.0);

    v.widgets.open.bg_fill = hover;
    v.widgets.open.bg_stroke = egui::Stroke::new(1.0_f32, prussian);
    v.widgets.open.fg_stroke = egui::Stroke::new(1.0_f32, ink);
    v.widgets.open.rounding = egui::Rounding::same(2.0);

    style.visuals = v;
    ctx.set_style(style);
}
