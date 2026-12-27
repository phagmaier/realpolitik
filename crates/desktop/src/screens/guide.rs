use eframe::egui::{Frame, Grid, Margin, ScrollArea, TextStyle, TextWrapMode, Ui, WidgetText};
use sim::{ResourceKind, Rulebook, Terrain, UnitKind, Yield};

use super::parts;
use crate::symbols::{self, Symbol};
use crate::{theme, wording};

const CONTROLS: [(&str, &str, &str); 16] = [
    ("Next decision, then end the turn", "Blue button", "Enter"),
    ("End the turn anyway", "End turn anyway", "Shift+Enter"),
    ("Select what is on a hex", "Click", "Arrows, then Space"),
    ("Move a unit, near or far", "Right-click", "Arrows, then M"),
    ("Found a city", "Button", "F"),
    ("Improve a hex, build a road", "Buttons", "I, R"),
    ("Skip, let sleep, explore, stop", "Buttons", "S, Z, E, X"),
    ("Add to a city's queue", "Buttons", "1 to 9"),
    ("Work, release or buy a hex", "Buttons", "W or B"),
    ("Technology tree, event log", "Research button, Log", "T, L"),
    (
        "Show yields, connections, minimap",
        "Yields, Connections, Hide",
        "Y, N, V",
    ),
    (
        "Pan, center on the cursor",
        "Drag or two fingers",
        "Shift+arrows, C",
    ),
    ("Jump across the world", "Minimap", "Ctrl+arrows"),
    (
        "Zoom the map, the whole window",
        "Wheel or pinch",
        "+ or −, Ctrl with + or −",
    ),
    ("Games, save or load quickly", "Games", "F10, F5, F9"),
    ("Settings, full screen", "Settings", "F2, F11"),
];

const SYMBOL_ROOM: f32 = 40.0;

pub(crate) fn show(book: &Rulebook, ui: &mut Ui) {
    let frame = Frame::new()
        .fill(theme::SHADED_PAPER)
        .inner_margin(Margin::same(14));
    frame.show(ui, |ui| {
        ui.set_min_size(ui.available_size());
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.label(theme::heading("Controls"));
            ui.label(theme::quiet("Tab moves through buttons. Escape goes back."));
            Grid::new("controls")
                .num_columns(3)
                .spacing([28.0, 2.0])
                .min_row_height(18.0)
                .show(ui, |ui| {
                    for (what, pointer, keys) in CONTROLS {
                        ui.label(what);
                        ui.label(pointer);
                        ui.label(theme::strong(keys));
                        ui.end_row();
                    }
                });
            ui.add_space(6.0);
            ui.label(theme::heading("Map symbols"));
            legend(book, ui);
            ui.add_space(4.0);
            ui.label("Your cities show citizens, turns to growth, then their work and its turns. – means no growth, ! that food is running out.");
            ui.label("A solid blue line is your border. A dashed red line is a foreign border, and small red diamonds dot the land inside it.");
            ui.label("Round marks are your units, filled while they can act. Red diamonds are foreign. A flag ends a long walk.");
            ui.label("With a city open, a yellow square marks a citizen you placed. + and − show where one would come and leave.");
            ui.label("A dotted route or outline crosses land out of sight, where a unit may have to stop early.");
            ui.label("Pale lines are roads. Connections shows roads in use thick, open ones thin, closed or damaged ones dashed.");
            ui.label("Hatched land is out of sight, as last seen. Dotted gray land is unexplored. Ringed marks are finds, dark once improved.");
        });
    });
}

fn legend(book: &Rulebook, ui: &mut Ui) {
    let terrain = [
        Terrain::Plain,
        Terrain::Hill,
        Terrain::Woodland,
        Terrain::Mountain,
        Terrain::Coast,
    ];
    let units = [
        UnitKind::Scout,
        UnitKind::Warrior,
        UnitKind::Swordsman,
        UnitKind::Settler,
        UnitKind::Worker,
    ];
    let yields = [
        Yield::Food,
        Yield::Production,
        Yield::Gold,
        Yield::Science,
        Yield::Culture,
    ];
    let improvements = book
        .improvements()
        .filter(|&kind| !book.is_road(kind) && !book.only_on_deposit(kind))
        .map(|kind| (symbols::of_improvement(kind), wording::title(kind.id())));
    let strategic = book
        .resources()
        .filter(|&kind| book.resource_kind(kind) == Some(ResourceKind::Strategic))
        .map(|kind| {
            let symbol = symbols::of_resource(book, kind);
            (symbol, wording::title(kind.id()))
        });
    let has = |sought| {
        let mut resources = book.resources();
        resources.any(|kind| book.resource_kind(kind) == Some(sought))
    };
    let finds = [
        (has(ResourceKind::Luxury), symbols::LUXURY, "Luxury"),
        (has(ResourceKind::Bonus), symbols::BONUS, "Bonus resource"),
        (
            book.has_natural_wonders(),
            symbols::NATURAL_WONDER,
            "Natural wonder",
        ),
        (book.has_ruins(), symbols::RUINS, "Ruins"),
    ];
    let finds = finds.into_iter().filter(|&(exists, ..)| exists);
    let finds = finds.map(|(_, symbol, name)| (symbol, name.into()));
    let terrain = terrain.map(|kind| (symbols::of_terrain(kind), wording::terrain(kind).into()));
    let units = units.map(|kind| (symbols::of_unit(kind), wording::unit(kind).into()));
    let citizen = (symbols::CITIZEN, "Citizen".into());
    let yields = yields.map(|kind| {
        let name = wording::capitalized(wording::yield_name(kind));
        (symbols::of_yield(kind), name)
    });
    let connections = [
        (symbols::LINKED, "Connected"),
        (symbols::BROKEN, "Cut off, damaged"),
        (symbols::CLOSED, "Closed road"),
    ];
    let connections = connections.map(|(symbol, name)| (symbol, name.into()));
    let land = terrain.into_iter().chain(improvements);
    let site = (symbols::CITY, "Good city site".into());
    let people = units.into_iter().chain([citizen, site]);
    let goods = yields.into_iter().chain(strategic).chain(finds);
    entries(ui, land.chain(people).chain(goods).chain(connections));
}

fn entries(ui: &mut Ui, entries: impl IntoIterator<Item = (Symbol, String)>) {
    ui.horizontal_wrapped(|ui| {
        for (symbol, name) in entries {
            let whole = Some(TextWrapMode::Extend);
            let name = WidgetText::from(name);
            let name = name.into_galley(ui, whole, f32::INFINITY, TextStyle::Body);
            if ui.available_size_before_wrap().x < SYMBOL_ROOM + name.size().x {
                ui.end_row();
            }
            parts::icon(ui, symbol, 10.0, theme::INK);
            ui.label(name);
            ui.add_space(10.0);
        }
    });
}
