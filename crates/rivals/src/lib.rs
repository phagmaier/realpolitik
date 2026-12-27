mod expansion;
mod growth;
mod memory;
mod morale;
mod outlook;
mod roads;
mod scouting;
mod trace;
mod treasury;

use std::cmp::Reverse;
use std::collections::BTreeSet;

use sim::{CityId, Hex, Journeys, Moves, Observation, Order, Rulebook, Unit, UnitId, UnitKind};

use outlook::Outlook;

pub use expansion::{best_known_site, sites_worth_settling};
pub use memory::Memory;
pub use scouting::where_to_look;
pub use trace::{Choice, Decision, Goal};

fn needs_research(observation: &Observation) -> bool {
    !observation.cities.is_empty() && observation.research.queue.is_empty()
}

pub struct Turn<'a> {
    memory: &'a mut Memory,
    finished_units: BTreeSet<UnitId>,
    finished_cities: BTreeSet<CityId>,
}

impl<'a> Turn<'a> {
    pub fn new(memory: &'a mut Memory) -> Self {
        Self {
            memory,
            finished_units: BTreeSet::new(),
            finished_cities: BTreeSet::new(),
        }
    }

    pub fn next(&mut self, observation: &Observation, book: &Rulebook) -> Decision {
        self.memory.update(observation);
        if !needs_research(observation)
            && let Some(decision) = self.scout(observation)
        {
            return decision;
        }
        let usual = observation.outside_a_golden_age(book);
        let outlook = Outlook::new(usual.as_ref().unwrap_or(observation), book);
        self.research(&outlook)
            .or_else(|| self.scout(observation))
            .or_else(|| self.settle(&outlook))
            .or_else(|| self.produce(&outlook))
            .or_else(|| self.improve(&outlook))
            .or_else(|| self.spend(&outlook))
            .unwrap_or_else(Decision::finish)
    }

    fn waiting(&self, observation: &Observation, kinds: &[UnitKind]) -> Vec<Unit> {
        observation
            .map
            .units
            .iter()
            .filter(|unit| {
                (unit.movement > Moves::ZERO || unit.kind == UnitKind::Settler)
                    && kinds.contains(&unit.kind)
                    && !self.finished_units.contains(&unit.id)
            })
            .copied()
            .collect()
    }

    fn march(
        &mut self,
        observation: &Observation,
        unit: Unit,
        journeys: &Journeys,
        to: Hex,
    ) -> Option<Order> {
        let path = journeys.steps_this_turn(to);
        if !path.is_empty() {
            return Some(Order::Move {
                unit: unit.id,
                path,
            });
        }
        let map = &observation.map;
        let route = journeys.route(to);
        let next = route.first()?;
        let gives_way = |other: &&Unit| {
            other.id != unit.id
                && other.kind.same_slot(unit.kind)
                && other.movement > Moves::ZERO
                && (other.kind != UnitKind::Settler
                    || unit.kind == UnitKind::Settler
                    || self.finished_units.contains(&other.id))
        };
        let may_move: Vec<_> = map.units.iter().filter(gives_way).copied().collect();
        let mut queue: Vec<_> = may_move
            .iter()
            .filter(|it| it.at == *next)
            .copied()
            .collect();
        let mut asked = 0;
        while let Some(&blocker) = queue.get(asked) {
            asked += 1;
            let exits = map.reachable(blocker.id).ok()?;
            let exit = exits.iter().map(|exit| exit.at).min_by_key(|at| {
                if route.contains(at) {
                    (true, Reverse(at.distance(unit.at)), *at)
                } else {
                    (false, Reverse(u32::MAX - at.distance(blocker.at)), *at)
                }
            });
            if let Some(exit) = exit {
                self.finished_units.insert(blocker.id);
                return Some(Order::Move {
                    unit: blocker.id,
                    path: map.journeys(blocker).steps_this_turn(exit),
                });
            }
            for behind in &may_move {
                if behind.at.distance(blocker.at) == 1 && !queue.contains(behind) {
                    queue.push(*behind);
                }
            }
        }
        None
    }
}
