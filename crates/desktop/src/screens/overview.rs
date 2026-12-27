use eframe::egui::{Label, Ui};
use sim::{Hex, ResourceKind, RoadCondition, TileDefinition};

use super::{network, parts, rewards};
use crate::app::{Action, App, Selection};
use crate::atlas::yield_groups;
use crate::decisions::Place;
use crate::{symbols, theme, wording};

pub(super) const TIGHT_ROW: f32 = 18.0;

pub(super) fn show(app: &App, ui: &mut Ui, actions: &mut Vec<Action>) {
    let observation = &app.view.observation;
    ui.label(theme::heading(app.view.name_of(observation.map.actor)));
    if app.show_connections && !observation.cities.is_empty() {
        network::cities(app, ui, actions);
        parts::empire_stocks(&app.view, ui);
        ui.separator();
        hex(app, ui);
        return;
    }
    for city in &observation.cities {
        let work = match city.queue.first() {
            Some(id) => wording::title(id),
            None => "nothing queued".into(),
        };
        let label = format!(
            "{}, {}: {work}",
            city.name,
            wording::citizens(city.population)
        );
        if parts::command(ui, true, &label, "").clicked() {
            actions.push(Action::Visit(Place::City(city.city)));
        }
    }
    for unit in &observation.map.units {
        let label = format!(
            "{}: {} of {} moves",
            wording::unit(unit.kind),
            unit.movement,
            unit.kind.allowance()
        );
        if parts::command(ui, true, &label, "").clicked() {
            actions.push(Action::Visit(Place::Unit(unit.id)));
        }
    }
    parts::empire_stocks(&app.view, ui);
    ui.separator();
    hex(app, ui);
}

pub(super) fn hex(app: &App, ui: &mut Ui) {
    let at = app.target();
    let observation = &app.view.observation;
    let map = &observation.map;
    let Some(seen) = map.tiles.get(&at) else {
        ui.label(theme::strong("Unexplored"));
        ui.label(theme::quiet(position(at)));
        return;
    };
    let mut name = wording::land(&seen.tile);
    if let Some(wonder) = seen.tile.wonder {
        name = wording::place(wonder.id());
    }
    if let Some(improvement) = seen.tile.improvement {
        name = format!("{name} with {}", wording::one(improvement.id()));
    }
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = TIGHT_ROW;
        ui.horizontal_wrapped(|ui| {
            ui.add(Label::new(theme::strong(name)).extend());
            ui.add(Label::new(theme::quiet(position(at))).extend());
        });
        ui.horizontal(|ui| {
            for (kind, count) in yield_groups(seen.tile.yields) {
                parts::icon(ui, symbols::of_yield(kind), 7.0, theme::INK);
                ui.label(format!("{count} {}", wording::yield_name(kind)));
            }
        });
    });
    if let Some(resource) = seen.tile.resource {
        ui.horizontal(|ui| {
            parts::icon(
                ui,
                symbols::of_resource(&app.view.book, resource),
                7.0,
                theme::INK,
            );
            let missing = missing_for(app, &seen.tile, seen.foreign_city.is_some());
            let name = wording::title(resource.id());
            ui.label(match missing {
                Some(missing) => format!("{name}, needs {missing}"),
                None => name,
            });
        });
        if let Some(asking) = rewards::who_asks_for(observation, resource) {
            ui.label(asking);
        }
    }
    let find = if seen.tile.wonder.is_some() {
        Some((symbols::NATURAL_WONDER, "Natural wonder, worked as it is"))
    } else {
        let ruins = (symbols::RUINS, "Ruins, for the first unit to enter");
        seen.tile.ruins.then_some(ruins)
    };
    if let Some((symbol, text)) = find {
        ui.horizontal(|ui| {
            parts::icon(ui, symbol, 7.0, theme::INK);
            ui.label(text);
        });
    }
    match seen.tile.terrain.land_cost() {
        Some(1) => ui.label("1 move to enter"),
        Some(cost) => ui.label(format!("{cost} moves to enter")),
        None => ui.label("Land units cannot enter"),
    };
    let is_center = observation.cities.iter().any(|city| city.at == at);
    match seen
        .tile
        .road
        .filter(|_| !is_center && seen.foreign_city.is_none())
    {
        Some(RoadCondition::Complete) => {
            ui.label("Road: ½ move to the next road hex");
        }
        Some(RoadCondition::Damaged) => {
            ui.label("Damaged road, no use until a worker repairs it");
        }
        None => {}
    }
    network::stretches(app, ui);
    let owner = observation
        .cities
        .iter()
        .find(|city| city.territory.contains(&at))
        .filter(|city| app.selection != Selection::City(city.city))
        .map(|city| format!("Belongs to {}", city.name))
        .or(seen.foreign_owner.map(|owner| {
            let name = app.view.name_of(owner);
            match &seen.foreign_city {
                Some(_) if app.view.is_city_state(owner) => format!("{name}, a city-state"),
                Some(city) => format!("{city}, a city of {name}"),
                None => format!("Belongs to {name}"),
            }
        }));
    if let Some(owner) = owner {
        ui.label(owner);
    }
    for unit in map.contacts.iter().filter(|unit| unit.at == at) {
        ui.label(format!(
            "{} of {}",
            wording::unit(unit.kind),
            app.view.name_of(unit.owner)
        ));
    }
    if !map.visible.contains(&at) {
        ui.label(theme::quiet(format!(
            "Out of sight. Last seen in round {}.",
            seen.last_seen
        )));
    }
}

fn missing_for(app: &App, tile: &TileDefinition, is_foreign_city: bool) -> Option<String> {
    let resource = tile.resource?;
    let book = &app.view.book;
    let observation = &app.view.observation;
    if observation.cities.iter().any(|city| city.at == tile.at) {
        if book.resource_kind(resource) == Some(ResourceKind::Bonus) {
            return None;
        }
        let technology = book.missing_technology(resource, &observation.effects)?;
        return Some(wording::title(technology));
    }
    let needed = book.connected_by(resource)?;
    (tile.improvement != Some(needed) && !is_foreign_city).then(|| wording::one(needed.id()))
}

fn position(at: Hex) -> String {
    wording::capitalized(&at.to_string())
}
