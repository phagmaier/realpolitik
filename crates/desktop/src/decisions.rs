use std::collections::BTreeSet;

use sim::{CityId, Hex, UnitId, Unresolved};

use crate::desk::View;
use crate::wording;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Place {
    Research,
    City(CityId),
    Unit(UnitId),
    Hex(Hex),
    Saves,
    Settings,
}

pub(crate) fn waiting(view: &View, skipped: &BTreeSet<UnitId>) -> Vec<Place> {
    let mut places: Vec<_> = view
        .unresolved
        .iter()
        .map(|decision| match *decision {
            Unresolved::IdleResearch => Place::Research,
            Unresolved::EmptyQueue { city } => Place::City(city),
            Unresolved::IdleSettler { settler: unit } | Unresolved::IdleUnit { unit } => {
                Place::Unit(unit)
            }
        })
        .filter(|place| !matches!(place, Place::Unit(unit) if skipped.contains(unit)))
        .collect();
    places.sort();
    places
}

pub(crate) fn following(waiting: &[Place], current: Option<Place>) -> Option<Place> {
    let later = waiting.iter().find(|&&place| Some(place) > current);
    later.or(waiting.first()).copied()
}

pub(crate) fn prompt(view: &View, place: Place) -> String {
    match place {
        Place::Research => "Choose research".into(),
        Place::City(id) => match view.city(id) {
            Some(city) => format!("Choose production: {}", city.name),
            None => "Choose production".into(),
        },
        Place::Unit(id) => match view.unit(id) {
            Some(unit) => format!("Give orders: {}", wording::unit(unit.kind)),
            None => "Give orders".into(),
        },
        Place::Hex(_) => "Look at the map".into(),
        Place::Saves => "Open saved games".into(),
        Place::Settings => "Open settings".into(),
    }
}
