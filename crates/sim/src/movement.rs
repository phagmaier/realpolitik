use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

use serde::Serialize;

use crate::city::City;
use crate::definition::Rules;
use crate::exploration::Exploration;
use crate::{Event, Hex, MapView, Refusal, Unit, UnitId};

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

impl MapView {
    fn unit_index(&self, id: UnitId) -> Result<usize, Refusal> {
        self.units
            .iter()
            .position(|unit| unit.id == id)
            .ok_or(Refusal::NoSuchUnit(id))
    }

    fn step(&self, unit: Unit, from: MovePreview, at: Hex) -> Result<MovePreview, Refusal> {
        if !self.size.contains(at) {
            return Err(Refusal::OffTheMap(at));
        }
        if from.at.distance(at) != 1 {
            return Err(Refusal::NotAdjacent {
                from: from.at,
                to: at,
            });
        }
        let terrain = self
            .tiles
            .get(&at)
            .map(|seen| seen.tile.terrain)
            .unwrap_or_default();
        let entry = terrain.land_cost().ok_or(Refusal::Impassable(at))?;
        if self.contacts.iter().any(|other| other.at == at)
            || self.units.iter().any(|other| {
                other.id != unit.id && other.at == at && other.kind.same_slot(unit.kind)
            })
        {
            return Err(Refusal::Occupied(at));
        }
        let edge = [from.at.min(at), from.at.max(at)];
        let cost = from.cost + entry + u8::from(self.rivers.contains(&edge));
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
        let mut best = BTreeMap::from([(unit.at, (0, false))]);
        let mut pending = BinaryHeap::from([Reverse((0, false, unit.at))]);
        while let Some(Reverse((cost, uncertain, at))) = pending.pop() {
            if cost == unit.movement || best[&at] != (cost, uncertain) {
                continue;
            }
            let from = MovePreview {
                at,
                cost,
                uncertain,
            };
            for to in self.size.neighbors(at) {
                let Ok(next) = self.step(unit, from, to) else {
                    continue;
                };
                let candidate = (next.cost, next.uncertain);
                if best.get(&to).is_none_or(|&known| candidate < known) {
                    best.insert(to, candidate);
                    pending.push(Reverse((next.cost, next.uncertain, to)));
                }
            }
        }
        best.remove(&unit.at);
        Ok(best
            .into_iter()
            .map(|(at, (cost, uncertain))| MovePreview {
                at,
                cost,
                uncertain,
            })
            .collect())
    }
}

impl Exploration {
    pub(crate) fn move_unit(
        &mut self,
        id: UnitId,
        path: &[Hex],
        rules: &Rules,
        cities: &[City],
        round: u32,
    ) -> Result<Event, Refusal> {
        self.view.preview_move(id, path)?;
        let index = self.view.unit_index(id)?;
        let mut unit = self.view.units[index];
        let initial = unit.movement;
        let mut stopped_before = None;
        for &at in path {
            let Ok(step) = self.view.step(unit, MovePreview::start(unit), at) else {
                stopped_before = Some(at);
                break;
            };
            unit.movement -= step.cost;
            unit.at = at;
            self.view.units[index] = unit;
            self.reveal(rules, cities, round);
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
