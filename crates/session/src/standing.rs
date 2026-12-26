use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use sim::{
    Event, Hex, Journeys, MapView, Moves, Order, Refusal, Unit, UnitId, UnitKind, Unresolved, World,
};

use crate::replay::Instructed;
use crate::{Committed, News, Session};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Standing {
    GoTo(Hex),
    Explore,
    Sleep,
}

impl Standing {
    fn moves(self) -> bool {
        self != Self::Sleep
    }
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
        let fits = |unit: &Unit| match order {
            Standing::GoTo(to) => map.size.contains(*to),
            Standing::Explore => UnitKind::EXPLORERS.contains(&unit.kind),
            Standing::Sleep => true,
        };
        if !map.unit(id).is_some_and(fits) {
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

struct Way {
    to: Hex,
    journeys: Journeys,
}

fn choose_way(
    world: &World,
    unit: Unit,
    order: Standing,
    closed: &BTreeSet<Hex>,
) -> Result<Option<Way>, Refusal> {
    let map = world.map();
    match order {
        Standing::Sleep => Ok(None),
        Standing::GoTo(to) => {
            let journeys = map.journeys_to(unit, to, closed)?;
            Ok(Some(Way { to, journeys }))
        }
        Standing::Explore if !UnitKind::EXPLORERS.contains(&unit.kind) => {
            Err(Refusal::CannotExplore)
        }
        Standing::Explore => {
            let journeys = map.journeys_avoiding(unit, closed);
            let to = rivals::where_to_look(&world.observe(), unit, &journeys)
                .ok_or(Refusal::NothingLeftToSee(unit.kind))?;
            Ok(Some(Way { to, journeys }))
        }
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
        let unit = *self.world.map().unit(id).ok_or(Refusal::NoSuchUnit(id))?;
        if let Some(order) = order {
            choose_way(&self.world, unit, order, &BTreeSet::new())?;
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
        let mut in_line: Vec<_> = self.standing.keys().copied().collect();
        let mut stuck: BTreeSet<_> = in_line.iter().copied().collect();
        loop {
            let mut anyone_moved = false;
            in_line.retain(|&id| {
                if self.walk(id, committed) {
                    anyone_moved = true;
                    stuck.remove(&id);
                }
                self.own_unit_in_the_way(id).is_some()
            });
            if !anyone_moved {
                break;
            }
        }
        for id in in_line {
            if let Some(blocker) = self.own_unit_in_the_way(id)
                && (stuck.contains(&id) || self.moving_order(blocker.id).is_none())
            {
                self.halt(id, Refusal::Occupied(blocker.at), committed);
            }
        }
    }

    fn moving_order(&self, id: UnitId) -> Option<Standing> {
        let order = self.standing.get(&id).copied();
        order.filter(|order| order.moves())
    }

    fn own_unit_in_the_way(&self, id: UnitId) -> Option<Unit> {
        let order = self.moving_order(id)?;
        let map = self.world.map();
        let walker = *map.unit(id).filter(|unit| unit.movement > Moves::ZERO)?;
        let way = choose_way(&self.world, walker, order, self.detours.get(&id)?).ok()??;
        let next = *way.journeys.route(way.to).first()?;
        let in_the_way = |other: &&Unit| other.at == next && other.kind.same_slot(walker.kind);
        map.units.iter().find(in_the_way).copied()
    }

    pub(crate) fn dismiss(&mut self, unit: UnitId) {
        self.standing.remove(&unit);
        self.detours.remove(&unit);
    }

    fn halt(&mut self, unit: UnitId, reason: Refusal, committed: &mut Committed) {
        self.dismiss(unit);
        let walker = self.world.map().unit(unit).expect("standing unit");
        self.journal.push(
            self.world.round(),
            walker.at,
            News::Halted {
                unit,
                kind: walker.kind,
                reason: reason.clone(),
            },
        );
        committed.halted.push(Halted { unit, reason });
    }

    fn walk(&mut self, id: UnitId, committed: &mut Committed) -> bool {
        let mut moved = false;
        while let Some(order) = self.moving_order(id) {
            let map = self.world.map();
            let unit = *map.unit(id).expect("a standing order has a living unit");
            if unit.movement == Moves::ZERO {
                break;
            }
            let closed = self.detours.entry(id).or_default();
            closed.retain(|at| !map.visible.contains(at));
            closed.extend(map.contacts.iter().map(|other| other.at));
            let path = match choose_way(&self.world, unit, order, closed) {
                Ok(way) => way.map_or_else(Vec::new, |way| way.journeys.steps_this_turn(way.to)),
                Err(reason) => {
                    self.halt(id, reason, committed);
                    break;
                }
            };
            if path.is_empty() {
                break;
            }
            let events = self
                .record(
                    map.actor,
                    &Order::Move { unit: id, path },
                    true,
                    &mut committed.travel,
                )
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
            let Standing::GoTo(to) = order else {
                continue;
            };
            if at == to {
                self.dismiss(id);
            } else if let Some(blocked) = stopped_before.filter(met) {
                self.halt(id, Refusal::Occupied(blocked), committed);
            }
        }
        moved
    }
}
