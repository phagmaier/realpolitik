use eframe::egui::Ui;
use session::Standing;
use sim::{Moves, Refusal, RoadCondition, Unit, UnitKind};

use super::{overview, parts, site};
use crate::app::{Action, App};
use crate::{symbols, theme, wording};

pub(super) fn show(app: &App, ui: &mut Ui, actions: &mut Vec<Action>) {
    let Some(unit) = app.selected_unit() else {
        return;
    };
    ui.horizontal(|ui| {
        parts::icon(ui, symbols::of_unit(unit.kind), 11.0, theme::OWN);
        ui.label(theme::heading(wording::unit(unit.kind)));
    });
    let projects = &app.view.observation.projects;
    if let Some(project) = projects.iter().find(|project| project.worker == unit.id) {
        let work = wording::one(project.improvement.id());
        let left = wording::turns(project.remaining);
        ui.label(format!("Building {work}: {left} left"));
    } else {
        ui.label(format!(
            "{} of {} moves left",
            unit.movement,
            unit.kind.allowance()
        ));
    }
    match unit.kind {
        UnitKind::Settler => found(app, ui, unit, actions),
        UnitKind::Worker => improve(app, ui, unit, actions),
        UnitKind::Scout | UnitKind::Warrior => explore(app, ui, unit, actions),
        UnitKind::Swordsman => {}
    }
    if let Some(resource) = app.view.book.needed_by(unit.kind) {
        let name = wording::name(resource.id());
        ui.label(theme::quiet(format!("Occupies 1 {name} while it exists.")));
    }
    let standing = app.standing();
    if let Some(walk) = &app.walk {
        ui.label(theme::strong(format!("Walking to {}", walk.to)));
        ui.label(wording::turns_left(walk));
        if parts::command(ui, app.accepts_orders(), "Stop walking", "X").clicked() {
            actions.push(Action::StopMoving);
        }
    }
    if standing.is_none() {
        let skipped = app.skipped.contains(&unit.id);
        let label = if skipped {
            "Stop skipping"
        } else {
            "Skip this turn"
        };
        if parts::command(ui, app.accepts_orders(), label, "S").clicked() {
            actions.push(Action::Skip);
        }
    }
    let asleep = standing == Some(Standing::Sleep);
    let label = if asleep { "Wake" } else { "Sleep" };
    if parts::command(ui, app.accepts_orders(), label, "Z").clicked() {
        actions.push(Action::Sleep);
    }
    ui.label(theme::quiet(
        "Right-click a hex to go there, near or far, or put the cursor on it and press M.",
    ));
    ui.separator();
    journey(app, ui, unit);
    site::show(app, ui);
    overview::hex(app, ui);
}

fn journey(app: &App, ui: &mut Ui, unit: &Unit) {
    let to = app.target();
    let Some(journeys) = app.journeys.as_ref().filter(|_| to != unit.at) else {
        return;
    };
    match journeys.turns(to) {
        Some(0) => ui.label("Reached this turn."),
        Some(1) => ui.label("Reached in 1 more turn."),
        Some(turns) => ui.label(format!("Reached in {turns} more turns.")),
        None => ui.label("No known way leads there."),
    };
    if journeys.is_uncertain(to) {
        ui.label(theme::warning("The way is partly out of sight."));
    }
}

fn explore(app: &App, ui: &mut Ui, unit: &Unit, actions: &mut Vec<Action>) {
    if app.standing() == Some(Standing::Explore) {
        ui.label(theme::strong("Exploring"));
        if parts::command(ui, app.accepts_orders(), "Stop exploring", "X").clicked() {
            actions.push(Action::StopMoving);
        }
        return;
    }
    if parts::command(ui, app.accepts_orders(), "Explore", "E").clicked() {
        actions.push(Action::Explore);
    }
    if unit.kind == UnitKind::Warrior {
        ui.label(theme::quiet("A warrior explores only near your cities."));
    }
}

fn found(app: &App, ui: &mut Ui, unit: &Unit, actions: &mut Vec<Action>) {
    let map = &app.view.observation.map;
    let refusal = map
        .blocked_sites
        .contains(&unit.at)
        .then_some(Refusal::TooClose);
    let allowed = refusal.is_none() && app.accepts_orders();
    if parts::command(ui, allowed, "Found a city", "F").clicked() {
        actions.push(Action::Found);
    }
    if let Some(refusal) = refusal {
        ui.label(theme::quiet(wording::refusal(&refusal)));
    }
}

fn improve(app: &App, ui: &mut Ui, unit: &Unit, actions: &mut Vec<Action>) {
    if unit.movement == Moves::ZERO {
        return;
    }
    let observation = &app.view.observation;
    let tile = &observation.map.tiles[&unit.at].tile;
    let is_damaged = tile.road == Some(RoadCondition::Damaged);
    let mut next_key = "I";
    for improvement in app.improvements_on(tile) {
        let is_road = app.view.book.is_road(improvement);
        match observation.preview_improvement(&app.view.book, unit.id, improvement) {
            Ok(project) => {
                let time = wording::turns(project.remaining);
                let label = if is_road && is_damaged {
                    format!("Repair the road in {time}")
                } else {
                    format!("Build {} in {time}", wording::one(improvement.id()))
                };
                let key = if is_road {
                    "R"
                } else {
                    std::mem::take(&mut next_key)
                };
                if parts::command(ui, app.accepts_orders(), &label, key).clicked() {
                    actions.push(Action::Improve(Some(improvement)));
                }
                if is_road {
                    ui.label(theme::quiet("Quicker steps, and a link between cities"));
                    if let Some(hexes) = app.view.book.road_hexes_per_gold() {
                        let hexes = match hexes {
                            1 => "Each road hex on your land costs".into(),
                            n => format!("Every {n} road hexes on your land cost"),
                        };
                        ui.label(theme::quiet(format!("{hexes} 1 gold each turn")));
                    }
                }
                if let Some(old) = tile.improvement.filter(|_| !is_road) {
                    let old = wording::name(old.id());
                    ui.label(theme::quiet(format!("Replaces the {old}")));
                }
                for effect in app.view.book.effects(improvement.id()) {
                    ui.label(theme::quiet(wording::effect(effect, false)));
                }
                let book = &app.view.book;
                if let Some(deposit) = tile.resource
                    && book.connects(improvement, tile)
                {
                    let from = wording::name(deposit.id());
                    for effect in book.effects(deposit.id()) {
                        let gain = wording::effect(effect, false);
                        ui.label(theme::quiet(format!("{gain} from {from}")));
                    }
                }
            }
            Err(refusal) => {
                let name = wording::title(improvement.id());
                let reason = match refusal {
                    Refusal::WrongTerrain(_) => "Wrong terrain.".into(),
                    Refusal::NotWorkable(_) => "Your land outside a city center only.".into(),
                    Refusal::ForeignLand(_) => "This land belongs to another empire.".into(),
                    Refusal::AlreadyImproved(_) if is_road => "This hex already has one.".into(),
                    Refusal::AlreadyImproved(_) => "This hex is already improved.".into(),
                    other => wording::refusal(&other),
                };
                ui.label(theme::quiet(format!("{name}: {reason}")));
            }
        }
    }
}
