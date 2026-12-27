use std::sync::Arc;

use eframe::egui::{
    Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin,
    RichText, Shadow, Stroke, TextStyle, Theme, Visuals, vec2,
};
use sim::Terrain;

pub(crate) const INK: Color32 = Color32::from_rgb(0x1c, 0x28, 0x33);
pub(crate) const SOFT_INK: Color32 = Color32::from_rgb(0x4d, 0x5b, 0x66);
pub(crate) const PAPER: Color32 = Color32::from_rgb(0xf0, 0xf2, 0xea);
pub(crate) const SHADED_PAPER: Color32 = Color32::from_rgb(0xdf, 0xe4, 0xd9);
pub(crate) const WASHED_OUT: Color32 = Color32::from_rgb(0xe2, 0xe5, 0xdb);
pub(crate) const UNCHARTED: Color32 = Color32::from_rgb(0x86, 0x92, 0x97);
pub(crate) const SURROUND: Color32 = Color32::from_rgb(0xd3, 0xd8, 0xcc);
pub(crate) const RULE: Color32 = Color32::from_rgb(0xb4, 0xbd, 0xb2);
pub(crate) const OWN: Color32 = Color32::from_rgb(0x1d, 0x4f, 0x91);
pub(crate) const OWN_PRESSED: Color32 = Color32::from_rgb(0x15, 0x3b, 0x6e);
pub(crate) const FOREIGN: Color32 = Color32::from_rgb(0xa8, 0x2b, 0x2b);
pub(crate) const FOREIGN_LAND: Color32 = Color32::from_rgb(0x7a, 0x2b, 0x6b);
pub(crate) const MARKED: Color32 = Color32::from_rgb(0xf4, 0xb9, 0x1f);
pub(crate) const WARNING: Color32 = Color32::from_rgb(0x8a, 0x3b, 0x12);
pub(crate) const ROAD: Color32 = Color32::from_rgb(0xf6, 0xea, 0xc8);
pub(crate) const ROAD_EDGE: Color32 = Color32::from_rgb(0x5f, 0x43, 0x28);
pub(crate) const RIVER: Color32 = Color32::from_rgb(0x35, 0x74, 0x9b);

const ROMAN: &str = "charter";
const BOLD: &str = "charter-bold";
const ITALIC: &str = "charter-italic";

pub(crate) fn land(terrain: Terrain) -> Color32 {
    match terrain {
        Terrain::Plain => Color32::from_rgb(0xd3, 0xdf, 0xa8),
        Terrain::Hill => Color32::from_rgb(0xdd, 0xc3, 0x8c),
        Terrain::Woodland => Color32::from_rgb(0x9f, 0xc0, 0x92),
        Terrain::Mountain => Color32::from_rgb(0xb9, 0xb3, 0xae),
        Terrain::Coast => Color32::from_rgb(0xa6, 0xcb, 0xd8),
    }
}

pub(crate) fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD.into()))
}

pub(crate) fn italic(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(ITALIC.into()))
}

pub(crate) fn heading(text: impl Into<String>) -> RichText {
    RichText::new(text).font(bold(21.0)).color(INK)
}

pub(crate) fn strong(text: impl Into<String>) -> RichText {
    RichText::new(text).font(bold(15.0)).color(INK)
}

pub(crate) fn quiet(text: impl Into<String>) -> RichText {
    RichText::new(text).size(13.0).color(SOFT_INK)
}

pub(crate) fn warning(text: impl Into<String>) -> RichText {
    RichText::new(text).font(bold(14.0)).color(WARNING)
}

fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::empty();
    let faces: [(&str, &'static [u8]); 3] = [
        (
            ROMAN,
            include_bytes!("../../../assets/fonts/XCharter-Roman.otf"),
        ),
        (
            BOLD,
            include_bytes!("../../../assets/fonts/XCharter-Bold.otf"),
        ),
        (
            ITALIC,
            include_bytes!("../../../assets/fonts/XCharter-Italic.otf"),
        ),
    ];
    for (name, bytes) in faces {
        fonts
            .font_data
            .insert(name.into(), Arc::new(FontData::from_static(bytes)));
        fonts
            .families
            .insert(FontFamily::Name(name.into()), vec![name.into()]);
    }
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts.families.insert(family, vec![ROMAN.into()]);
    }
    fonts
}

fn visuals() -> Visuals {
    let mut visuals = Visuals::light();
    let corners = CornerRadius::same(2);
    visuals.panel_fill = PAPER;
    visuals.window_fill = PAPER;
    visuals.window_stroke = Stroke::new(1.0, INK);
    visuals.window_corner_radius = corners;
    visuals.menu_corner_radius = corners;
    visuals.extreme_bg_color = Color32::WHITE;
    visuals.faint_bg_color = SHADED_PAPER;
    visuals.weak_text_color = Some(SOFT_INK);
    visuals.selection.bg_fill = OWN;
    visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.error_fg_color = WARNING;
    visuals.warn_fg_color = WARNING;
    let shadow = Shadow {
        offset: [0, 2],
        blur: 6,
        spread: 0,
        color: Color32::from_black_alpha(50),
    };
    visuals.window_shadow = shadow;
    visuals.popup_shadow = shadow;
    let widgets = &mut visuals.widgets;
    for (widget, fill, edge) in [
        (&mut widgets.noninteractive, PAPER, RULE),
        (&mut widgets.inactive, SHADED_PAPER, RULE),
        (&mut widgets.hovered, Color32::WHITE, INK),
        (&mut widgets.active, Color32::WHITE, OWN),
        (&mut widgets.open, Color32::WHITE, INK),
    ] {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = Stroke::new(1.0, edge);
        widget.fg_stroke = Stroke::new(1.0, INK);
        widget.corner_radius = corners;
        widget.expansion = 0.0;
    }
    widgets.active.bg_stroke = Stroke::new(2.0, OWN);
    visuals
}

pub(crate) fn install(ctx: &Context) {
    ctx.set_fonts(fonts());
    ctx.set_theme(Theme::Light);
    ctx.set_visuals_of(Theme::Light, visuals());
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, 13.0),
            (TextStyle::Body, 15.0),
            (TextStyle::Button, 15.0),
            (TextStyle::Monospace, 14.0),
        ]
        .map(|(style, size)| (style, FontId::proportional(size)))
        .into_iter()
        .chain([(TextStyle::Heading, bold(21.0))])
        .collect();
        style.spacing.item_spacing = vec2(8.0, 5.0);
        style.spacing.button_padding = vec2(8.0, 4.0);
        style.spacing.interact_size.y = 26.0;
        style.spacing.window_margin = Margin::same(10);
        style.animation_time = 0.0;
        style.interaction.selectable_labels = false;
        style.interaction.tooltip_delay = 0.2;
    });
}
