use std::collections::BTreeSet;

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
    let name = wording::city(report.city);
    let place = Place::City(report.city);
    let (Some(old), Some(new)) = (before.city(report.city), after.city(report.city)) else {
        return;
    };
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
        .filter(|(_, seen)| seen.foreign_city)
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
        if let Some(at) = unit.map(|unit| unit.at).or(border.map(|&(at, _)| at)) {
            introduced.insert(empire);
            let text = format!("Met {}", wording::empire(empire));
            alerts.push(Alert::note(text, Place::Hex(at)));
        }
    }
    for (at, owner) in foreign_cities(after).difference(&foreign_cities(before)) {
        let owner = owner.map_or_else(|| "a rival".into(), wording::empire);
        alerts.push(Alert::note(
            format!("Found a city of {owner}"),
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
                wording::empire(unit.owner)
            );
            alerts.push(Alert::note(text, Place::Hex(unit.at)));
        }
    }
}
