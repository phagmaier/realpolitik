use std::collections::BTreeSet;

use session::Halted;
use sim::{ActorId, CityReport, Event, Hex, Quantity, Settlement, UnitKind};

use crate::decisions::Place;
use crate::desk::View;
use crate::wording;

#[derive(Clone, Debug)]
pub(crate) struct Alert {
    pub(crate) text: String,
    pub(crate) place: Place,
    pub(crate) urgent: bool,
}

impl Alert {
    pub(crate) fn note(text: String, place: Place) -> Self {
        Self {
            text,
            place,
            urgent: false,
        }
    }

    pub(crate) fn urgent(text: String, place: Place) -> Self {
        Self {
            text,
            place,
            urgent: true,
        }
    }
}

pub(crate) fn from_events(before: &View, after: &View, events: &[Event]) -> Vec<Alert> {
    let mut alerts = Vec::new();
    for event in events {
        if let Event::Settled(accounts) = event {
            settled(before, after, accounts, &mut alerts);
        }
    }
    sightings(before, after, &mut alerts);
    alerts
}

pub(crate) fn stopped(view: &View, halted: &Halted) -> Alert {
    let name = view.unit(halted.unit).map(|unit| wording::unit(unit.kind));
    let text = format!(
        "{} stopped. {}",
        name.unwrap_or("Unit"),
        wording::refusal(&halted.reason)
    );
    Alert::urgent(text, Place::Unit(halted.unit))
}

fn settled(before: &View, after: &View, accounts: &Settlement, alerts: &mut Vec<Alert>) {
    for id in &accounts.research.completed {
        let text = format!("Discovered {}", wording::title(id));
        alerts.push(Alert::note(text, Place::Research));
    }
    for report in &accounts.cities {
        city_settled(before, after, report, alerts);
    }
    for unit in &accounts.spawned {
        let text = format!("{} ready for orders", wording::unit(unit.kind));
        alerts.push(Alert::note(text, Place::Unit(unit.id)));
    }
    for tile in &accounts.improved {
        if let Some(improvement) = tile.improvement {
            let text = format!("{} finished", wording::title(improvement.id()));
            alerts.push(Alert::note(text, Place::Hex(tile.at)));
        }
    }
    for delivery in &after.observation.pending {
        let text = format!(
            "No room for a new {}. Clear a hex.",
            wording::unit(delivery.kind).to_lowercase()
        );
        alerts.push(Alert::urgent(text, Place::Hex(delivery.at)));
    }
}

fn city_settled(before: &View, after: &View, report: &CityReport, alerts: &mut Vec<Alert>) {
    let place = Place::City(report.city);
    let (Some(old), Some(new)) = (before.city(report.city), after.city(report.city)) else {
        return;
    };
    let name = &new.name;
    let trained_settler = report
        .completed
        .as_ref()
        .and_then(|id| after.book.product(id))
        .is_some_and(|product| product.kind == sim::ProductKind::Unit(UnitKind::Settler));
    let citizens = report.population + u32::from(trained_settler);
    if citizens > old.population {
        let text = format!("{name} grew to {}", wording::citizens(citizens));
        alerts.push(Alert::note(text, place));
    } else if citizens < old.population {
        let text = format!("{name} starved to {}", wording::citizens(citizens));
        alerts.push(Alert::urgent(text, place));
    }
    if let Some(id) = &report.completed {
        let text = format!("{name} finished {}", wording::title(id));
        alerts.push(Alert::note(text, place));
    }
    if let Some(at) = report.claimed {
        alerts.push(Alert::note(
            format!("{name} claimed new land"),
            Place::Hex(at),
        ));
    }
    if report.production_lost > Quantity::default() {
        let lost = wording::amount(report.production_lost);
        let reason = match new.queue.first() {
            Some(id) => format!("{} needs four citizens", wording::title(id)),
            None => "nothing was queued".into(),
        };
        alerts.push(Alert::urgent(
            format!("{name} lost {lost} production: {reason}"),
            place,
        ));
    }
}

fn foreign_cities(view: &View) -> BTreeSet<(Hex, Option<ActorId>)> {
    let tiles = view.observation.map.tiles.iter();
    tiles
        .filter(|(_, seen)| seen.foreign_city.is_some())
        .map(|(&at, seen)| (at, seen.foreign_owner))
        .collect()
}

fn sightings(before: &View, after: &View, alerts: &mut Vec<Alert>) {
    let (old, new) = (&before.observation, &after.observation);
    let mut introduced = BTreeSet::new();
    for &empire in new.discoveries.keys() {
        if old.discoveries.contains_key(&empire) {
            continue;
        }
        let unit = new.map.contacts.iter().find(|unit| unit.owner == empire);
        let border = new.map.borders.iter().find(|(_, owner)| *owner == empire);
        let name = after.empire(empire);
        introduced.insert(empire);
        alerts.push(
            match unit.map(|unit| unit.at).or(border.map(|&(at, _)| at)) {
                Some(at) => Alert::note(format!("Met {name}"), Place::Hex(at)),
                None => Alert::note(format!("Met {name}, now out of sight"), Place::Research),
            },
        );
    }
    for (at, owner) in foreign_cities(after).difference(&foreign_cities(before)) {
        let owner = owner.map_or("a rival", |owner| after.empire(owner));
        let name = new.map.tiles[at].foreign_city.as_deref();
        alerts.push(Alert::note(
            format!("Found {}, a city of {owner}", name.unwrap_or_default()),
            Place::Hex(*at),
        ));
    }
    for unit in &new.map.contacts {
        let seen_before = old
            .map
            .contacts
            .iter()
            .any(|other| (other.owner, other.id) == (unit.owner, unit.id));
        if !seen_before && !introduced.contains(&unit.owner) {
            let text = format!(
                "Sighted a {} of {}",
                wording::unit(unit.kind).to_lowercase(),
                after.empire(unit.owner)
            );
            alerts.push(Alert::note(text, Place::Hex(unit.at)));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::Arc;

    use serde_json::json;
    use sim::{Content, Order, UnitId, World};

    use super::*;

    const RULES: &str = include_str!("../../../content/rules.json");

    fn seen(world: &World) -> View {
        View {
            observation: world.observe(),
            unresolved: Vec::new(),
            standing: BTreeMap::new(),
            detours: BTreeMap::new(),
            book: Arc::new(world.rulebook().clone()),
        }
    }

    #[test]
    fn a_rival_that_passes_through_sight_during_its_own_turn_is_still_reported() {
        let at = |column: u16| Hex { column, row: 0 };
        let definition = json!({
            "map": {"columns": 9, "rows": 1, "tiles": []},
            "city_center": {},
            "buildings": [],
            "settler": {"id": 1, "at": at(0)},
            "rivals": [{"actor": 2}],
            "units": [{"owner": 2, "id": 1, "kind": "scout", "at": at(3)}]
        });
        let definition = serde_json::from_value(definition).unwrap();
        let mut world = World::new(&definition, Content::load(RULES).unwrap()).unwrap();
        let before = seen(&world);
        world.begin_turn(1, 1);
        world
            .apply(&Order::Move {
                unit: UnitId(1),
                path: vec![at(2), at(1), at(2), at(3)],
            })
            .unwrap();
        world.begin_turn(0, 2);
        let after = seen(&world);
        assert!(after.observation.map.contacts.is_empty());
        let alerts = from_events(&before, &after, &[]);
        let [alert] = alerts.as_slice() else {
            panic!("expected one alert, got {alerts:?}")
        };
        assert_eq!(alert.text, "Met Phoenicia, now out of sight");
        assert_eq!(alert.place, Place::Research);
    }

    #[test]
    fn a_city_founded_in_sight_is_reported_by_name_and_owner() {
        let at = |column: u16| Hex { column, row: 0 };
        let definition = json!({
            "map": {"columns": 9, "rows": 1, "tiles": []},
            "city_center": {},
            "buildings": [],
            "settler": {"id": 1, "at": at(2)},
            "rivals": [{"actor": 2}],
            "units": [{"owner": 2, "id": 1, "kind": "settler", "at": at(3)}]
        });
        let definition = serde_json::from_value(definition).unwrap();
        let mut world = World::new(&definition, Content::load(RULES).unwrap()).unwrap();
        let before = seen(&world);
        world.begin_turn(1, 1);
        world
            .apply(&Order::FoundCity { settler: UnitId(1) })
            .unwrap();
        world.begin_turn(0, 2);
        let alerts = from_events(&before, &seen(&world), &[]);
        let [alert] = alerts.as_slice() else {
            panic!("expected one alert, got {alerts:?}")
        };
        assert_eq!(alert.text, "Found Tyre, a city of Phoenicia");
        assert_eq!(alert.place, Place::Hex(at(3)));
    }
}
