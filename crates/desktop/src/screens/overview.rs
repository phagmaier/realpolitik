use eframe::egui::Ui;
use sim::Hex;

use super::parts;
use crate::app::{Action, App, Selection};
use crate::atlas::yield_groups;
use crate::decisions::Place;
use crate::{symbols, theme, wording};

const TIGHT_ROW: f32 = 18.0;

pub(super) fn show(app: &App, ui: &mut Ui, actions: &mut Vec<Action>) {
    let observation = &app.view.observation;
    ui.label(theme::heading(app.view.empire(observation.map.actor)));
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
    let mut name = wording::terrain(seen.tile.terrain).to_owned();
    if let Some(improvement) = seen.tile.improvement {
        name = format!("{name} with {}", wording::one(improvement.id()));
    }
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = TIGHT_ROW;
        ui.horizontal(|ui| {
            ui.label(theme::strong(name));
            ui.label(theme::quiet(position(at)));
        });
        ui.horizontal(|ui| {
            for (resource, count) in yield_groups(seen.tile.yields) {
                parts::icon(ui, symbols::of_resource(resource), 7.0, theme::INK);
                ui.label(format!("{count} {}", wording::resource(resource)));
            }
        });
    });
    match seen.tile.terrain.land_cost() {
        Some(1) => ui.label("1 move to enter"),
        Some(cost) => ui.label(format!("{cost} moves to enter")),
        None => ui.label("Land units cannot enter"),
    };
    let owner = observation
        .cities
        .iter()
        .find(|city| city.territory.contains(&at))
        .filter(|city| app.selection != Selection::City(city.city))
        .map(|city| format!("Belongs to {}", city.name))
        .or(seen.foreign_owner.map(|owner| {
            let owner = app.view.empire(owner);
            match &seen.foreign_city {
                Some(name) => format!("{name}, a city of {owner}"),
                None => format!("Belongs to {owner}"),
            }
        }));
    if let Some(owner) = owner {
        ui.label(owner);
    }
    for unit in map.contacts.iter().filter(|unit| unit.at == at) {
        ui.label(format!(
            "{} of {}",
            wording::unit(unit.kind),
            app.view.empire(unit.owner)
        ));
    }
    if !map.visible.contains(&at) {
        ui.label(theme::quiet(format!(
            "Out of sight. Last seen in round {}.",
            seen.last_seen
        )));
    }
}

fn position(at: Hex) -> String {
    wording::capitalized(&at.to_string())
}
