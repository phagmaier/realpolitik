use sim::{Hex, Journeys, Observation, Unit, UnitKind};

use crate::Turn;
use crate::outlook::Outlook;
use crate::trace::{Candidate, Decision, Goal, Points, ranked};

const PATROL_RADIUS: u32 = 6;
const STALE_AFTER: u32 = 20;

pub fn where_to_look(seen: &Observation, unit: Unit, journeys: &Journeys) -> Option<Hex> {
    Some(places_to_look(seen, unit, journeys).first()?.item)
}

fn places_to_look(seen: &Observation, unit: Unit, journeys: &Journeys) -> Vec<Candidate<Hex, 3>> {
    let near_home = |at: Hex| {
        seen.cities
            .iter()
            .any(|city| city.at.distance(at) <= PATROL_RADIUS)
    };
    let mut options = ranked(journeys.destinations().filter_map(|(at, turns)| {
        if unit.kind == UnitKind::Warrior && !near_home(at) {
            return None;
        }
        let mut unknown = 0;
        let mut stale = 0;
        for tile in seen.map.sight_from(at, unit.kind) {
            match seen.map.tiles.get(&tile) {
                None => unknown += 1,
                Some(old) if seen.round - old.last_seen >= STALE_AFTER => stale += 1,
                Some(_) => {}
            }
        }
        let interest = if unknown > 0 { unknown } else { stale };
        (interest > 0).then(|| Candidate {
            item: at,
            score: interest * 100 / Points::from(turns + 1),
            factors: [
                ("unknown_tiles", unknown),
                ("stale_tiles", stale),
                ("turns", Points::from(turns)),
            ],
        })
    }));
    let reveals = |option: &Candidate<Hex, 3>| option.factors[0].1 > 0;
    if options.iter().any(reveals) {
        options.retain(reveals);
    }
    options
}

impl Turn<'_> {
    pub(crate) fn scout(&mut self, outlook: &Outlook) -> Option<Decision> {
        for unit in self.waiting(outlook.observation, &UnitKind::EXPLORERS) {
            let journeys = outlook.observation.map.journeys(unit);
            let decision = self.explore(outlook, unit, &journeys);
            if decision.is_some() {
                return decision;
            }
            self.finished_units.insert(unit.id);
        }
        None
    }

    pub(crate) fn explore(
        &mut self,
        outlook: &Outlook,
        unit: Unit,
        journeys: &Journeys,
    ) -> Option<Decision> {
        let options = places_to_look(outlook.observation, unit, journeys);
        let best = options.first()?.item;
        let order = self.march(outlook.observation, unit, journeys, best)?;
        Some(Decision::new(Goal::Explore, order, &options))
    }
}
