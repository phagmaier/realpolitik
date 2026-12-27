use std::collections::BTreeSet;

use eframe::egui::Ui;
use sim::{
    ActorId, CityView, Connection, KnownLink, LinkChange, Resource, ResourceKind, RoadCondition,
    RoadWay, Stock,
};

use super::{parts, rewards};
use crate::app::{Action, App};
use crate::camera::{SIDES, neighbor};
use crate::changes::{self, Figure};
use crate::decisions::Place;
use crate::desk::View;
use crate::network::{self, Stretch, WayToJoin};
use crate::{theme, wording};

const SIDE_NAMES: [&str; SIDES] = [
    "east",
    "southeast",
    "southwest",
    "west",
    "northwest",
    "northeast",
];
const MOST_CITIES_LISTED: usize = 4;

pub(super) fn cities(app: &App, ui: &mut Ui, actions: &mut Vec<Action>) {
    ui.label(theme::strong("Connections to the capital"));
    for city in &app.view.observation.cities {
        let mut label = format!("{}: {}", city.name, network::state(&app.view, city));
        if city.connection.pays() {
            let gold = network::gold_from_connection(&app.view, city);
            label.push_str(&format!(", {} gold", wording::signed(gold)));
        }
        if parts::command(ui, true, &label, "").clicked() {
            actions.push(Action::Visit(Place::City(city.city)));
        }
    }
}

pub(super) fn city(app: &App, ui: &mut Ui, city: &CityView) {
    let view = &app.view;
    let capital = &view.observation.cities[0];
    if city.city == capital.city {
        return;
    }
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let Connection::Isolated { unhappy, .. } = city.connection else {
            let gold = wording::signed(network::gold_from_connection(view, city));
            ui.label(format!("Connected to {}: {gold} gold", capital.name));
            if app.show_connections {
                ui.label(theme::quiet(route(view, city)));
            }
            return;
        };
        let is_cut_off = network::is_cut_off(view, city);
        if !is_cut_off && !app.show_connections {
            let text = format!("Not connected to {}. N shows why.", capital.name);
            ui.label(theme::quiet(text));
            return;
        }
        let state = if is_cut_off {
            "Cut off from"
        } else {
            "Not connected to"
        };
        ui.label(theme::warning(format!("{state} {}", capital.name)));
        ui.label(theme::quiet(stopped(view, city, unhappy)));
        ui.label(theme::quiet(still_works(view, city)));
        for line in who_can_open(view, city) {
            ui.label(theme::quiet(line));
        }
        if let Some(way) = &app.way_to_join {
            ui.label(theme::quiet(way_to_join(view, city, way)));
        }
    });
}

fn route(view: &View, city: &CityView) -> String {
    let Connection::Connected(route) = &city.connection else {
        return String::new();
    };
    let seen = &view.observation;
    let mut text = format!("Its route costs {}.", route.cost);
    let links = seen.links.iter();
    let crossed = links.filter(|known| route.links.contains(&known.link.id));
    let mut needed: Vec<(ActorId, Option<u32>)> = Vec::new();
    for known in crossed {
        let Some(owner) = known.link.controller.filter(|&it| seen.may_close(it)) else {
            continue;
        };
        let end = passage_ends(view, known);
        match needed.iter_mut().find(|(other, _)| *other == owner) {
            Some((_, first)) => *first = [*first, end].into_iter().flatten().min(),
            None => needed.push((owner, end)),
        }
    }
    for (owner, end) in needed {
        let until = end.map(|end| format!(" until round {end}"));
        text.push_str(&format!(
            " It needs passage through {}{}.",
            view.name_of(owner),
            until.unwrap_or_default()
        ));
    }
    text
}

fn passage_ends(view: &View, known: &KnownLink) -> Option<u32> {
    let seen = &view.observation;
    let mut rights = seen.passage_rights.iter().map(|known| &known.right);
    rights
        .find(|right| right.link == known.link.id && right.empire == seen.map.actor)
        .and_then(|right| right.until)
}

fn is_strategic(view: &View, resource: Resource) -> bool {
    view.book.resource_kind(resource) == Some(ResourceKind::Strategic)
}

fn supplies(view: &View, city: &CityView) -> String {
    let held = city.resources.iter().filter(|(_, stock)| stock.supply > 0);
    let held = held.map(|(&resource, stock)| {
        let name = wording::name(resource.id());
        match stock.short {
            _ if !is_strategic(view, resource) => name,
            0 => format!("{name} ({} spare)", stock.spare),
            short => format!("{name} ({short} too few)"),
        }
    });
    held.collect::<Vec<_>>().join(" and ")
}

fn supply_change(view: &View, resource: Resource, old: &Stock, new: &Stock) -> Option<String> {
    let name = wording::name(resource.id());
    let is_strategic = is_strategic(view, resource);
    let left = |stock: &Stock| match (is_strategic, stock.short) {
        (false, _) => (stock.supply, false),
        (true, 0) => (stock.spare, false),
        (true, short) => (short, true),
    };
    let (before, after) = (left(old), left(new));
    if before == after {
        return None;
    }
    let spare = if is_strategic { "spare " } else { "" };
    let now = match after {
        (short, true) => format!("{short} {name} too few"),
        (0, false) => format!("no {spare}{name}"),
        (count, false) => format!("{count} {spare}{name}"),
    };
    let was = match before {
        (short, true) => format!("{short} too few"),
        (count, false) => count.to_string(),
    };
    Some(format!("{now} (was {was})"))
}

fn stopped(view: &View, city: &CityView, unhappy: u32) -> String {
    let gold = network::gold_from_connection(view, city);
    let mut lost = vec![format!("{} gold each turn", wording::amount(gold))];
    let pool = supplies(view, &view.observation.cities[0]);
    if !pool.is_empty() {
        lost.push(format!("the shared {pool}"));
    }
    let lead = if network::is_cut_off(view, city) {
        "Stopped"
    } else {
        "Missing"
    };
    let mut text = format!("{lead}: {}.", lost.join(", "));
    if !supplies(view, city).is_empty() {
        text.push_str(" The others go without its resources.");
    }
    if unhappy > 0 {
        text.push_str(&format!(" {} unhappy.", wording::citizens(unhappy)));
    }
    text
}

fn still_works(view: &View, city: &CityView) -> String {
    let mut kept = vec!["its own yields".to_owned()];
    let own = supplies(view, city);
    if !own.is_empty() {
        kept.push(format!("its own {own}"));
    }
    format!("Still works: {}, units and buildings.", kept.join(", "))
}

fn who_can_open(view: &View, city: &CityView) -> Vec<String> {
    let seen = &view.observation;
    let obstacles: Vec<_> = city.connection.obstacles(&seen.links).collect();
    let verb = if obstacles.len() > 1 { "must" } else { "can" };
    let lines: Vec<_> = obstacles
        .into_iter()
        .map(|known| {
            let link = &known.link;
            let is_damaged = |at: &&sim::Hex| {
                let seen = seen.map.tiles.get(at);
                seen.is_some_and(|seen| seen.tile.road == Some(RoadCondition::Damaged))
            };
            let damaged = link.hexes.iter().find(is_damaged);
            let at = damaged.unwrap_or(&link.hexes[link.hexes.len() / 2]);
            let owner = link.controller.filter(|&it| it != seen.map.actor);
            let who = owner.map_or("A worker", |owner| view.name_of(owner));
            let what = match (known.permitted, damaged) {
                (true, _) => "repair",
                (false, None) => "open",
                (false, Some(_)) => "open and repair",
            };
            format!("{who} {verb} {what} the road at {at}.")
        })
        .collect();
    if lines.is_empty() {
        let capital = &seen.cities[0].name;
        vec![format!("No road you know of joins it to {capital}.")]
    } else {
        lines
    }
}

fn way_to_join(view: &View, city: &CityView, way: &WayToJoin) -> String {
    let seen = &view.observation;
    let mut obstacles = city.connection.obstacles(&seen.links);
    let goes_round = obstacles.any(|known| !known.permitted);
    let (way, uncertain) = match way {
        WayToJoin::Road { way, uncertain, .. } => (way, *uncertain),
        WayToJoin::Needs(id) => {
            return format!("Building a road needs {} first.", wording::title(id));
        }
        WayToJoin::Unknown if goes_round => return "No way round is known.".into(),
        WayToJoin::Unknown => return "No way to build a road here is known.".into(),
    };
    let lead = if goes_round {
        "Way round"
    } else {
        "To connect it"
    };
    let doubt = if uncertain {
        " Part of the way is out of sight, so it may not work."
    } else {
        ""
    };
    format!("{lead}: {}.{doubt}", road_work(view, way))
}

pub(super) fn road_work(view: &View, way: &RoadWay) -> String {
    let work = match way.unpaved[..] {
        [at] => format!("1 more hex of road, {at}"),
        _ => format!("{} more hexes of road", way.unpaved.len()),
    };
    let projects = view.observation.projects.iter();
    let underway = projects.filter(|project| way.unpaved.contains(&project.at));
    let left: Vec<_> = underway.map(|project| project.remaining).collect();
    let time = if left.len() == way.unpaved.len() {
        let last = left.into_iter().max().unwrap_or_default();
        format!("done in {}", wording::turns(last))
    } else {
        format!("about {} for one worker", wording::turns(way.rounds))
    };
    format!("{work}, {time}")
}

pub(super) fn stretches(app: &App, ui: &mut Ui) {
    if app.stretches.is_empty() {
        return;
    }
    let view = &app.view;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        for stretch in &app.stretches {
            ui.label(theme::strong(title(view, stretch, app.target())));
            ui.label(theme::quiet(standing(view, stretch)));
            for line in forecast(view, stretch) {
                ui.label(theme::quiet(line));
            }
        }
    });
}

fn title(view: &View, stretch: &Stretch, at: sim::Hex) -> String {
    let size = view.observation.map.size;
    let owner = match stretch.known.link.controller {
        None => "Road on open land".into(),
        Some(owner) if owner == view.observation.map.actor => "Your road".into(),
        Some(owner) => format!("Road of {}", view.name_of(owner)),
    };
    let side = (0..SIDES).find(|&side| {
        let next = neighbor(at, side, size);
        next.is_some() && next == stretch.next
    });
    match side {
        Some(side) => format!("{owner}, {}", SIDE_NAMES[side]),
        None => owner,
    }
}

fn standing(view: &View, stretch: &Stretch) -> String {
    let known = &stretch.known;
    let seen = &view.observation;
    let is_foreign = known.link.controller.is_some_and(|it| it != seen.map.actor);
    let mut rights = seen.passage_rights.iter();
    let covers_part = rights
        .any(|it| it.partly && it.right.link == known.link.id && it.right.empire == seen.map.actor);
    let mut parts = Vec::new();
    if known.link.condition == RoadCondition::Damaged {
        parts.push("Damaged.".to_owned());
    }
    if covers_part {
        parts.push("Open to you only in part.".into());
    } else if !known.permitted {
        parts.push("Closed to you.".into());
    } else if is_foreign {
        let is_open_to_all = known.link.controller.is_some_and(|it| !seen.may_close(it));
        parts.push(match passage_ends(view, known) {
            _ if is_open_to_all => "Open to everyone.".into(),
            Some(end) => format!("Open to you until round {end}."),
            None => "Open to you.".into(),
        });
    }
    let names = stretch.users.iter().filter_map(|&id| view.city(id));
    let names: Vec<_> = names.map(|city| city.name.as_str()).collect();
    parts.push(match &names[..] {
        [] => "None of your cities uses it.".into(),
        names if names.len() > MOST_CITIES_LISTED => format!("{} cities use it.", names.len()),
        [name] => format!("{name} uses it."),
        names => format!("{} use it.", names.join(", ")),
    });
    parts.join(" ")
}

fn forecast(view: &View, stretch: &Stretch) -> Vec<String> {
    let owner = stretch.known.link.controller;
    let owner = owner.map_or("its owner", |owner| view.name_of(owner));
    let condition = match stretch.change {
        LinkChange::Passage(true) => format!("If {owner} opens it"),
        LinkChange::Passage(false) => format!("If {owner} closes it"),
        LinkChange::Condition(RoadCondition::Damaged) => "If it is damaged".into(),
        LinkChange::Condition(RoadCondition::Complete) => "Once repaired".into(),
    };
    let mut lines: Vec<_> = stretch
        .after
        .iter()
        .filter_map(|after| outcome(view, view.city(after.city)?, after))
        .collect();
    if lines.is_empty() {
        return vec![format!("{condition}, nothing changes for you.")];
    }
    let more = lines.len().saturating_sub(MOST_CITIES_LISTED);
    lines.truncate(MOST_CITIES_LISTED);
    if more > 0 {
        lines.push(format!("{more} more of your cities change."));
    }
    lines[0] = format!("{condition}, {}", lines[0]);
    lines.extend(score_change(view, &stretch.after));
    lines
}

fn score_change(view: &View, after: &[CityView]) -> Option<String> {
    let seen = &view.observation;
    let was = seen.happiness?.score;
    let score = seen.happiness_with(after)?.score;
    (score != was).then(|| format!("Happiness: {score}, was {was}."))
}

fn outcome(view: &View, before: &CityView, after: &CityView) -> Option<String> {
    let name = &after.name;
    let lead = match (&before.connection, &after.connection) {
        (Connection::Connected(_), Connection::Isolated { .. }) => {
            Some(format!("{name} is cut off"))
        }
        (Connection::Isolated { .. }, Connection::Connected(route)) if route.uncertain => {
            Some(format!("{name} may be connected"))
        }
        (Connection::Isolated { .. }, Connection::Connected(_)) => {
            Some(format!("{name} is connected"))
        }
        (Connection::Connected(old), Connection::Connected(new)) if old.links != new.links => {
            let takes = if new.uncertain { "may take" } else { "takes" };
            let (old, new) = (old.cost, new.cost);
            Some(format!(
                "{name} {takes} another way, route cost {new}, was {old}"
            ))
        }
        _ => None,
    };
    let yields = changes::yields(before, after);
    let mut details: Vec<_> = yields.iter().map(Figure::words).collect();
    if let Connection::Isolated { unhappy, .. } = after.connection
        && !before.connection.is_isolated()
        && after.mood.is_none()
        && unhappy > 0
    {
        details.push(format!("{unhappy} unhappy"));
    }
    let nothing = Stock::default();
    let kinds = before.resources.keys().chain(after.resources.keys());
    let kinds: BTreeSet<_> = kinds.collect();
    for &resource in kinds {
        let of = |city: &CityView| city.resources.get(&resource).copied().unwrap_or(nothing);
        details.extend(supply_change(view, resource, &of(before), &of(after)));
    }
    if let Some(wish) = before.wish.filter(|wish| {
        let [was, is] = [before, after].map(|city| rewards::supplies(city, wish.luxury));
        is && !was
    }) {
        details.push(format!("celebrates {}", wording::title(wish.luxury.id())));
    }
    match (lead, details.is_empty()) {
        (None, true) => None,
        (Some(lead), true) => Some(format!("{lead}.")),
        (lead, false) => {
            let lead = lead.unwrap_or_else(|| name.clone());
            Some(format!("{lead}: {}.", details.join(", ")))
        }
    }
}
