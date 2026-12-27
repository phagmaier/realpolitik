use eframe::egui::{Button, Frame, Grid, Margin, ScrollArea, Sense, Ui, vec2};
use sim::{Climate, Feature, Improvement, ResourceKind, Rulebook, Terrain, UnitKind, Yield};

use super::parts;
use crate::app::{Action, Page, Screen};
use crate::atlas::{self, Land};
use crate::symbols::{self, Symbol};
use crate::{theme, wording};

const CONTROLS: [(&str, &str, &str); 17] = [
    ("Next decision, then end the turn", "Blue button", "Enter"),
    ("End the turn anyway", "End turn anyway", "Shift+Enter"),
    ("Select what is on a hex", "Click", "Arrows, then Space"),
    ("Move a unit, near or far", "Right-click", "Arrows, then M"),
    ("Found a city", "Button", "F"),
    ("Improve a hex, build a road", "Buttons", "I, R"),
    ("Skip, let sleep, explore, stop", "Buttons", "S, Z, E, X"),
    ("Add to a city's queue", "Buttons", "1 to 9"),
    ("Work, release or buy a hex", "Buttons", "W or B"),
    (
        "Invest in a building, buy a unit",
        "Buttons",
        "G, or H to K",
    ),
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

const MARKS: [&str; 6] = [
    "Your cities show citizens, turns to growth, then their work and its turns. – means no growth, ! that food is running out.",
    "A solid blue line is your border. A dashed red line is a foreign border, and small red diamonds dot the land inside it.",
    "Round marks are your units, filled while they can act. Red diamonds are foreign. A flag ends a long walk.",
    "With a city open, a yellow square marks a citizen you placed. + and − show where one would come and leave.",
    "A dotted route or outline crosses land out of sight, where a unit may have to stop early.",
    "Pale lines are roads. Connections shows roads in use thick, open ones thin, closed or damaged ones dashed.",
];
const SYMBOL: f32 = 10.0;
const GAP: f32 = 10.0;
const BESIDE: f32 = 10.0;
const SWATCH: f32 = 16.0;

enum Picture {
    Symbol(Symbol),
    Land(Land, Option<Improvement>),
}

pub(crate) fn show(book: &Rulebook, page: Page, ui: &mut Ui, actions: &mut Vec<Action>) {
    let frame = Frame::new()
        .fill(theme::SHADED_PAPER)
        .inner_margin(Margin::same(14));
    frame.show(ui, |ui| {
        ui.set_min_size(ui.available_size());
        ui.horizontal(|ui| {
            for (other, name) in [(Page::Controls, "Controls"), (Page::Map, "Map")] {
                let button = Button::selectable(page == other, name);
                if ui.add(button).clicked() && page != other {
                    actions.push(Action::Show(Screen::Guide(other)));
                }
            }
            ui.label(theme::quiet("F1 turns the page. Escape goes back."));
        });
        ui.add_space(8.0);
        ScrollArea::vertical()
            .id_salt(page)
            .auto_shrink(false)
            .show(ui, |ui| match page {
                Page::Controls => controls(ui),
                Page::Map => map(book, ui),
            });
    });
}

fn controls(ui: &mut Ui) {
    Grid::new("controls")
        .num_columns(3)
        .spacing([28.0, 8.0])
        .min_row_height(18.0)
        .show(ui, |ui| {
            for (what, pointer, keys) in CONTROLS {
                ui.label(what);
                ui.label(pointer);
                ui.label(theme::strong(keys));
                ui.end_row();
            }
        });
    ui.add_space(8.0);
    ui.label("Tab moves through buttons.");
}

fn map(book: &Rulebook, ui: &mut Ui) {
    ui.label(theme::heading("Land"));
    entries(ui, lands().chain(improvements(book)));
    ui.label("Pale land is out of sight, as last seen. Brown paper is unexplored. Towns grow with their citizens.");
    ui.add_space(6.0);
    ui.label(theme::heading("Resources and finds"));
    entries(ui, finds(book));
    ui.label(
        "Each sits in a ring at the foot of its hex. The ring turns dark once it is improved.",
    );
    ui.add_space(6.0);
    ui.label(theme::heading("Cities, units and roads"));
    entries(ui, marks());
    for text in MARKS {
        ui.label(text);
    }
}

fn improvements(book: &Rulebook) -> impl Iterator<Item = (Picture, String)> {
    let kinds = book.improvements().filter(|&kind| !book.is_road(kind));
    kinds.map(|kind| {
        let ground = plain(Climate::Temperate);
        let picture = Picture::Land(ground, Some(kind));
        (picture, wording::title(kind.id()))
    })
}

fn finds(book: &Rulebook) -> impl Iterator<Item = (Picture, String)> {
    let kinds = [
        ResourceKind::Strategic,
        ResourceKind::Luxury,
        ResourceKind::Bonus,
    ];
    let resources = kinds.into_iter().flat_map(move |sought| {
        let resources = book.resources();
        resources.filter(move |&kind| book.resource_kind(kind) == Some(sought))
    });
    let resources = resources.map(|kind| {
        let symbol = symbols::of_resource(book, kind);
        (symbol, wording::title(kind.id()))
    });
    let others = [
        (
            book.has_natural_wonders(),
            symbols::NATURAL_WONDER,
            "Natural wonder",
        ),
        (book.has_ruins(), symbols::RUINS, "Ruins"),
    ];
    let others = others.into_iter().filter(|&(exists, ..)| exists);
    let others = others.map(|(_, symbol, name)| (symbol, name.into()));
    let finds = resources.chain(others);
    finds.map(|(symbol, name)| (Picture::Symbol(symbol), name))
}

fn marks() -> impl Iterator<Item = (Picture, String)> {
    let units = [
        UnitKind::Scout,
        UnitKind::Warrior,
        UnitKind::Swordsman,
        UnitKind::Settler,
        UnitKind::Worker,
    ];
    let units = units.map(|kind| (symbols::of_unit(kind), wording::unit(kind).into()));
    let yields = [
        Yield::Food,
        Yield::Production,
        Yield::Gold,
        Yield::Science,
        Yield::Culture,
    ];
    let yields = yields.map(|kind| {
        let name = wording::capitalized(wording::yield_name(kind));
        (symbols::of_yield(kind), name)
    });
    let others = [
        (symbols::CITIZEN, "Citizen"),
        (symbols::HAPPY, "Happy"),
        (symbols::UNHAPPY, "Unhappy"),
        (symbols::GOLDEN_AGE, "Golden age"),
        (symbols::CITY, "Good city site"),
        (symbols::LINKED, "Connected"),
        (symbols::BROKEN, "Cut off, damaged"),
        (symbols::CLOSED, "Closed road"),
    ];
    let others = others.map(|(symbol, name)| (symbol, name.into()));
    let marks = units.into_iter().chain(yields).chain(others);
    marks.map(|(symbol, name)| (Picture::Symbol(symbol), name))
}

fn plain(climate: Climate) -> Land {
    Land {
        terrain: Terrain::Plain,
        climate,
        feature: None,
    }
}

fn lands() -> impl Iterator<Item = (Picture, String)> {
    let climates = [
        (Climate::Temperate, "Plain"),
        (Climate::Tropical, "Tropics"),
        (Climate::Steppe, "Steppe"),
        (Climate::Desert, "Desert"),
        (Climate::Cold, "Cold land"),
    ];
    let climates = climates.map(|(climate, name)| (plain(climate), name));
    let features = [
        (Climate::Tropical, Feature::Marsh, "Marsh"),
        (Climate::Desert, Feature::Floodplain, "Floodplain"),
        (Climate::Desert, Feature::Oasis, "Oasis"),
    ];
    let features = features.map(|(climate, feature, name)| {
        let feature = Some(feature);
        let ground = plain(climate);
        (Land { feature, ..ground }, name)
    });
    let terrain = [
        Terrain::Hill,
        Terrain::Woodland,
        Terrain::Mountain,
        Terrain::Coast,
    ];
    let terrain = terrain.map(|terrain| {
        let ground = plain(Climate::Temperate);
        (Land { terrain, ..ground }, wording::terrain(terrain))
    });
    let lands = climates.into_iter().chain(terrain).chain(features);
    lands.map(|(land, name)| (Picture::Land(land, None), name.into()))
}

fn entries(ui: &mut Ui, entries: impl IntoIterator<Item = (Picture, String)>) {
    ui.horizontal_wrapped(|ui| {
        for (picture, name) in entries {
            let name = parts::whole(ui, name);
            let radius = match picture {
                Picture::Symbol(_) => SYMBOL,
                Picture::Land(..) => SWATCH,
            };
            parts::next_in_row(ui, GAP, 2.0 * radius + BESIDE + name.size().x);
            match picture {
                Picture::Symbol(symbol) => parts::icon(ui, symbol, SYMBOL, theme::INK),
                Picture::Land(land, improvement) => swatch(ui, land, improvement),
            }
            ui.label(name);
        }
    });
}

fn swatch(ui: &mut Ui, land: Land, improvement: Option<Improvement>) {
    let size = vec2(2.0 * SWATCH, 2.0 * SWATCH);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    atlas::swatch(ui.painter(), rect.center(), SWATCH, land, improvement);
}
