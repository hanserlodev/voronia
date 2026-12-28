mod about;
mod economy_overviews;
mod footer;
mod info;
mod layers;
mod modals;
mod options;
pub mod overviews;
pub mod style;
mod tools;
mod world_tools;

pub use about::show as about_tab;
pub use footer::show as footer_bar;
pub use info::show as info_tab;
pub use layers::show as layers_tab;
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
            TabId::Info => "Info",
            TabId::Tools => "Tools",
            TabId::Options => "Options",
            TabId::Style => "Style",
            TabId::About => "About",
        }
    }
}

/// Applies Voronia's bespoke dark cartographic theme (deep slate-ink surfaces,
/// warm parchment-gold accents, soft rounded cards, comfortable spacing).
pub fn apply_voronia_theme(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.window_margin = egui::Margin::same(12.0);
    style.spacing.indent = 14.0;

    let mut v = egui::Visuals::dark();
    let bg_deep = egui::Color32::from_rgb(0x13, 0x17, 0x1f);
    let bg_panel = egui::Color32::from_rgb(0x18, 0x1d, 0x27);
    let bg_widget = egui::Color32::from_rgb(0x22, 0x29, 0x36);
    let bg_hover = egui::Color32::from_rgb(0x2c, 0x35, 0x46);
    let bg_active = egui::Color32::from_rgb(0x36, 0x41, 0x56);
    let stroke_subtle = egui::Color32::from_rgb(0x2d, 0x36, 0x47);
    let accent_gold = egui::Color32::from_rgb(0xd4, 0xa2, 0x59);
    let accent_gold_bg = egui::Color32::from_rgba_unmultiplied(0xd4, 0xa2, 0x59, 46);
    let text_primary = egui::Color32::from_rgb(0xe8, 0xec, 0xf3);
    let text_muted = egui::Color32::from_rgb(0x9d, 0xa7, 0xb8);

    v.panel_fill = bg_panel;
    v.window_fill = bg_panel;
    v.faint_bg_color = bg_deep;
    v.extreme_bg_color = bg_deep;
    v.window_rounding = egui::Rounding::same(8.0);
    v.window_stroke = egui::Stroke::new(1.0_f32, stroke_subtle);
    v.window_shadow = egui::epaint::Shadow {
        offset: egui::vec2(0.0, 6.0),
        blur: 18.0,
        spread: 0.0,
        color: egui::Color32::from_black_alpha(110),
    };
    v.menu_rounding = egui::Rounding::same(6.0);
    v.override_text_color = None;

    v.selection.bg_fill = accent_gold_bg;
    v.selection.stroke = egui::Stroke::new(1.2_f32, accent_gold);
    v.hyperlink_color = accent_gold;

    v.widgets.noninteractive.bg_fill = bg_panel;
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, stroke_subtle);
    v.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, text_muted);
    v.widgets.noninteractive.rounding = egui::Rounding::same(5.0);

    v.widgets.inactive.bg_fill = bg_widget;
    v.widgets.inactive.weak_bg_fill = bg_widget;
    v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, stroke_subtle);
    v.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, text_primary);
    v.widgets.inactive.rounding = egui::Rounding::same(5.0);

    v.widgets.hovered.bg_fill = bg_hover;
    v.widgets.hovered.weak_bg_fill = bg_hover;
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, accent_gold);
    v.widgets.hovered.fg_stroke = egui::Stroke::new(1.2_f32, egui::Color32::WHITE);
    v.widgets.hovered.rounding = egui::Rounding::same(5.0);

    v.widgets.active.bg_fill = bg_active;
    v.widgets.active.weak_bg_fill = bg_active;
    v.widgets.active.bg_stroke = egui::Stroke::new(1.5_f32, accent_gold);
    v.widgets.active.fg_stroke = egui::Stroke::new(1.5_f32, egui::Color32::WHITE);
    v.widgets.active.rounding = egui::Rounding::same(5.0);

    v.widgets.open.bg_fill = bg_hover;
    v.widgets.open.bg_stroke = egui::Stroke::new(1.0_f32, accent_gold);
    v.widgets.open.fg_stroke = egui::Stroke::new(1.0_f32, text_primary);
    v.widgets.open.rounding = egui::Rounding::same(5.0);

    style.visuals = v;
    ctx.set_style(style);
}
