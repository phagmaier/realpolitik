use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use serde::Serialize;

use crate::{Event, Hex, MapView, Refusal, Unit, UnitId, World};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct MovePreview {
    pub at: Hex,
    pub cost: u8,
    pub uncertain: bool,
}

impl MovePreview {
    fn start(unit: Unit) -> Self {
        Self {
            at: unit.at,
            cost: 0,
            uncertain: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Arrival {
    turns: u32,
    spent: u8,
    uncertain: bool,
}

#[derive(Clone, Debug)]
pub struct Journeys {
    start: Hex,
    arrivals: BTreeMap<Hex, (Arrival, Hex)>,
}

impl Journeys {
    pub fn turns(&self, to: Hex) -> Option<u32> {
        self.arrivals.get(&to).map(|(arrival, _)| arrival.turns)
    }

    pub fn is_uncertain(&self, to: Hex) -> bool {
        let arrival = self.arrivals.get(&to);
        arrival.is_some_and(|(arrival, _)| arrival.uncertain)
    }

    pub fn destinations(&self) -> impl Iterator<Item = (Hex, u32)> {
        self.arrivals
            .iter()
            .map(|(&at, (arrival, _))| (at, arrival.turns))
    }

    pub fn route(&self, to: Hex) -> Vec<Hex> {
        self.trace_back(to, u32::MAX)
    }

    pub fn steps_this_turn(&self, to: Hex) -> Vec<Hex> {
        self.trace_back(to, 0)
    }

    fn trace_back(&self, to: Hex, last_turn: u32) -> Vec<Hex> {
        let mut steps = Vec::new();
        let mut at = to;
        while at != self.start {
            let Some(&(arrival, from)) = self.arrivals.get(&at) else {
                return Vec::new();
            };
            if arrival.turns <= last_turn {
                steps.push(at);
            }
            at = from;
        }
        steps.reverse();
        steps
    }
}

impl MapView {
    fn unit_index(&self, id: UnitId) -> Result<usize, Refusal> {
        self.units
            .iter()
            .position(|unit| unit.id == id)
            .ok_or(Refusal::NoSuchUnit(id))
    }

    fn entry_cost(&self, from: Hex, at: Hex) -> Result<u8, Refusal> {
        if !self.size.contains(at) {
            return Err(Refusal::OffTheMap(at));
        }
        if from.distance(at) != 1 {
            return Err(Refusal::NotAdjacent { from, to: at });
        }
        let terrain = self
            .tiles
            .get(&at)
            .map(|seen| seen.tile.terrain)
            .unwrap_or_default();
        let entry = terrain.land_cost().ok_or(Refusal::Impassable(at))?;
        let edge = [from.min(at), from.max(at)];
        Ok(entry + u8::from(self.rivers.contains(&edge)))
    }

    fn step(&self, unit: Unit, from: MovePreview, at: Hex) -> Result<MovePreview, Refusal> {
        let cost = from.cost + self.entry_cost(from.at, at)?;
        if self.contacts.iter().any(|other| other.at == at)
            || self.units.iter().any(|other| {
                other.id != unit.id && other.at == at && other.kind.same_slot(unit.kind)
            })
        {
            return Err(Refusal::Occupied(at));
        }
        if cost > unit.movement {
            return Err(Refusal::InsufficientMovement(at));
        }
        Ok(MovePreview {
            at,
            cost,
            uncertain: from.uncertain || !self.visible.contains(&at),
        })
    }

    pub fn preview_move(&self, id: UnitId, path: &[Hex]) -> Result<MovePreview, Refusal> {
        let unit = self.units[self.unit_index(id)?];
        if path.is_empty() {
            return Err(Refusal::EmptyPath);
        }
        path.iter().try_fold(MovePreview::start(unit), |from, &at| {
            self.step(unit, from, at)
        })
    }

    pub fn reachable(&self, id: UnitId) -> Result<Vec<MovePreview>, Refusal> {
        let unit = self.units[self.unit_index(id)?];
        Ok(self
            .search(unit, 0)
            .arrivals
            .into_iter()
            .filter(|&(at, _)| at != unit.at)
            .map(|(at, (arrival, _))| MovePreview {
                at,
                cost: arrival.spent,
                uncertain: arrival.uncertain,
            })
            .collect())
    }

    pub fn journeys(&self, unit: Unit) -> Journeys {
        self.search(unit, u32::MAX)
    }

    fn search(&self, unit: Unit, last_turn: u32) -> Journeys {
        let foreign: BTreeSet<_> = self.contacts.iter().map(|other| other.at).collect();
        let crowded: BTreeSet<_> = self
            .units
            .iter()
            .filter(|other| other.id != unit.id && other.kind.same_slot(unit.kind))
            .map(|other| other.at)
            .collect();
        let start = Arrival {
            turns: 0,
            spent: 0,
            uncertain: false,
        };
        let mut arrivals = BTreeMap::from([(unit.at, (start, unit.at))]);
        let mut pending = BinaryHeap::from([Reverse((start, unit.at))]);
        while let Some(Reverse((now, from))) = pending.pop() {
            if arrivals[&from].0 != now {
                continue;
            }
            for to in self.size.neighbors(from) {
                let Ok(cost) = self.entry_cost(from, to) else {
                    continue;
                };
                let first_turn = now.turns == 0;
                let allowance = if first_turn {
                    unit.movement
                } else {
                    unit.kind.allowance()
                };
                let spent = now.spent + cost;
                let continues = spent <= allowance && !(first_turn && crowded.contains(&to));
                let next = Arrival {
                    turns: now.turns + u32::from(!continues),
                    spent: if continues { spent } else { cost },
                    uncertain: now.uncertain || !self.visible.contains(&to),
                };
                if next.turns > last_turn
                    || foreign.contains(&to)
                    || arrivals.get(&to).is_some_and(|&(known, _)| known <= next)
                {
                    continue;
                }
                arrivals.insert(to, (next, from));
                pending.push(Reverse((next, to)));
            }
        }
        Journeys {
            start: unit.at,
            arrivals,
        }
    }
}

impl World {
    pub(crate) fn move_unit(&mut self, id: UnitId, path: &[Hex]) -> Result<Event, Refusal> {
        self.map().preview_move(id, path)?;
        let index = self.map().unit_index(id)?;
        let mut unit = self.map().units[index];
        let initial = unit.movement;
        let mut stopped_before = None;
        for &at in path {
            let Ok(step) = self.map().step(unit, MovePreview::start(unit), at) else {
                stopped_before = Some(at);
                break;
            };
            unit.movement -= step.cost;
            unit.at = at;
            self.move_and_reveal(index, unit);
        }
        Ok(Event::Moved {
            unit: id,
            at: unit.at,
            spent: initial - unit.movement,
            remaining: unit.movement,
            stopped_before,
        })
    }
}
