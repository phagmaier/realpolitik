use std::collections::BTreeMap;

use sim::{CityId, Hex, UnitId, Unresolved};

use crate::desk::View;
use crate::wording;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rest {
    ThisTurn,
    UntilWoken,
}

pub(crate) type Resting = BTreeMap<UnitId, Rest>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    Research,
    City(CityId),
    Unit(UnitId),
    Hex(Hex),
    Saves,
}

pub(crate) fn waiting(view: &View, resting: &Resting) -> Vec<Place> {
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
        .filter(|place| !matches!(place, Place::Unit(unit) if resting.contains_key(unit)))
        .collect();
    places.sort_by_key(|place| match place {
        Place::Research => 0,
        Place::City(_) => 1,
        _ => 2,
    });
    places
}

pub(crate) fn following(waiting: &[Place], current: Option<Place>) -> Option<Place> {
    let current = current.and_then(|place| waiting.iter().position(|&other| other == place));
    let next = current.map_or(0, |index| (index + 1) % waiting.len());
    waiting.get(next).copied()
}

pub(crate) fn prompt(view: &View, place: Place) -> String {
    match place {
        Place::Research => "Choose research".into(),
        Place::City(city) => format!("Choose production: {}", wording::city(city)),
        Place::Unit(id) => match view.unit(id) {
            Some(unit) => format!("Give orders: {}", wording::unit(unit.kind)),
            None => "Give orders".into(),
        },
        Place::Hex(_) => "Look at the map".into(),
        Place::Saves => "Open saved games".into(),
    }
}
