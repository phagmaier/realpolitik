use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use sim::{Event, Hex, MapView, Order, Refusal, Unit, UnitId, Unresolved};

use crate::replay::Instructed;
use crate::{Committed, Session};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Standing {
    GoTo(Hex),
    Sleep,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Instruction {
    pub unit: UnitId,
    #[serde(deserialize_with = "Option::deserialize")]
    pub order: Option<Standing>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Halted {
    pub unit: UnitId,
    #[serde(serialize_with = "in_words")]
    pub reason: Refusal,
}

fn in_words<S: serde::Serializer>(reason: &Refusal, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_str(reason)
}

pub(crate) fn validate(standing: &BTreeMap<UnitId, Standing>, map: &MapView) -> Result<(), String> {
    for (&id, order) in standing {
        let on_the_map = match order {
            Standing::GoTo(to) => map.size.contains(*to),
            Standing::Sleep => true,
        };
        if map.unit(id).is_none() || !on_the_map {
            return Err(format!("invalid saved standing order for unit {}", id.0));
        }
    }
    Ok(())
}

pub(crate) fn commanded_unit(order: &Order) -> Option<UnitId> {
    match *order {
        Order::Move { unit, .. }
        | Order::FoundCity { settler: unit }
        | Order::Improve { worker: unit, .. } => Some(unit),
        _ => None,
    }
}

impl Session {
    pub fn standing(&self) -> &BTreeMap<UnitId, Standing> {
        &self.standing
    }

    pub fn detours(&self) -> &BTreeMap<UnitId, BTreeSet<Hex>> {
        &self.detours
    }

    pub fn unresolved_decisions(&self) -> Vec<Unresolved> {
        let mut unresolved = self.world.unresolved_decisions();
        if self.human_turn() {
            self.leave_out_standing(&mut unresolved);
        }
        unresolved
    }

    pub(crate) fn leave_out_standing(&self, unresolved: &mut Vec<Unresolved>) {
        unresolved.retain(|decision| match decision {
            Unresolved::IdleUnit { unit } | Unresolved::IdleSettler { settler: unit } => {
                !self.standing.contains_key(unit)
            }
            _ => true,
        });
    }

    pub fn instruct(&mut self, instruction: Instruction) -> Result<Committed, Refusal> {
        self.instructions.push(Instructed {
            after_orders: self.history.len(),
            instruction,
        });
        if !self.human_turn() {
            return Err(Refusal::NotYourTurn);
        }
        let Instruction { unit: id, order } = instruction;
        let map = self.world.map();
        let unit = *map.unit(id).ok_or(Refusal::NoSuchUnit(id))?;
        if let Some(Standing::GoTo(to)) = order {
            map.journeys_to(unit, to, &BTreeSet::new())?;
        }
        self.dismiss(id);
        if let Some(order) = order {
            self.standing.insert(id, order);
        }
        let mut committed = Committed::default();
        self.walk(id, &mut committed);
        Ok(committed)
    }

    pub(crate) fn continue_standing(&mut self, committed: &mut Committed) {
        let walkers: Vec<_> = self.standing.keys().copied().collect();
        let mut stuck: BTreeSet<_> = walkers.iter().copied().collect();
        loop {
            let mut anyone_moved = false;
            for &id in &walkers {
                if self.walk(id, committed) {
                    anyone_moved = true;
                    stuck.remove(&id);
                }
            }
            if !anyone_moved {
                break;
            }
        }
        for id in walkers {
            if let Some(blocker) = self.own_unit_in_the_way(id)
                && (stuck.contains(&id) || self.destination(blocker.id).is_none())
            {
                self.halt(id, Refusal::Occupied(blocker.at), committed);
            }
        }
    }

    fn destination(&self, id: UnitId) -> Option<Hex> {
        match self.standing.get(&id)? {
            Standing::GoTo(to) => Some(*to),
            Standing::Sleep => None,
        }
    }

    fn own_unit_in_the_way(&self, id: UnitId) -> Option<Unit> {
        let to = self.destination(id)?;
        let map = self.world.map();
        let walker = *map.unit(id).filter(|unit| unit.movement > 0)?;
        let journeys = map.journeys_to(walker, to, self.detours.get(&id)?).ok()?;
        let next = *journeys.route(to).first()?;
        let in_the_way = |other: &&Unit| other.at == next && other.kind.same_slot(walker.kind);
        map.units.iter().find(in_the_way).copied()
    }

    pub(crate) fn dismiss(&mut self, unit: UnitId) {
        self.standing.remove(&unit);
        self.detours.remove(&unit);
    }

    fn halt(&mut self, unit: UnitId, reason: Refusal, committed: &mut Committed) {
        self.dismiss(unit);
        committed.halted.push(Halted { unit, reason });
    }

    fn walk(&mut self, id: UnitId, committed: &mut Committed) -> bool {
        let mut moved = false;
        while let Some(to) = self.destination(id) {
            let map = self.world.map();
            let unit = *map.unit(id).expect("a standing order has a living unit");
            if unit.movement == 0 {
                break;
            }
            let closed = self.detours.entry(id).or_default();
            closed.retain(|at| !map.visible.contains(at));
            closed.extend(map.contacts.iter().map(|other| other.at));
            let path = match map.journeys_to(unit, to, closed) {
                Ok(journeys) => journeys.steps_this_turn(to),
                Err(reason) => {
                    self.halt(id, reason, committed);
                    break;
                }
            };
            if path.is_empty() {
                break;
            }
            let events = self
                .record(map.actor, &Order::Move { unit: id, path }, true)
                .expect("a step from the player's own route is legal");
            let [
                Event::Moved {
                    at, stopped_before, ..
                },
            ] = events[..]
            else {
                unreachable!("a move reports only where it ended")
            };
            committed.events.extend(events);
            moved = true;
            let contacts = &self.world.map().contacts;
            let met = |hex: &Hex| contacts.iter().any(|other| other.at == *hex);
            if at == to {
                self.dismiss(id);
            } else if let Some(blocked) = stopped_before.filter(met) {
                self.halt(id, Refusal::Occupied(blocked), committed);
            }
        }
        moved
    }
}
