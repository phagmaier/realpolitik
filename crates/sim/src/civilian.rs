use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::city::City;
use crate::content::Source;
use crate::definition::Rules;
use crate::{Effects, Hex, Improvement, MapView, Refusal, TileDefinition, Unit, UnitId, UnitKind};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Delivery {
    pub at: Hex,
    pub kind: UnitKind,
    pub count: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub worker: UnitId,
    pub tile: TileDefinition,
    pub remaining: u16,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Civilians {
    pub(crate) projects: BTreeMap<UnitId, Project>,
    pub(crate) pending: VecDeque<Delivery>,
    starting_ids: BTreeSet<UnitId>,
    next_id: u32,
}

impl Civilians {
    pub(crate) fn new(view: &MapView) -> Self {
        Self {
            projects: BTreeMap::new(),
            pending: VecDeque::new(),
            starting_ids: view.units.iter().map(|unit| unit.id).collect(),
            next_id: 1,
        }
    }

    pub(crate) fn validate(&self, map: &MapView) -> Result<(), String> {
        let mut ids = BTreeSet::new();
        for unit in &map.units {
            if !ids.insert(unit.id)
                || !map.size.contains(unit.at)
                || unit.movement > unit.kind.allowance()
                || (unit.id.0 >= self.next_id && !self.starting_ids.contains(&unit.id))
            {
                return Err(format!("invalid saved unit {}", unit.id.0));
            }
        }
        for (id, project) in &self.projects {
            if *id != project.worker
                || project.remaining == 0
                || !map.units.iter().any(|u| {
                    u.id == *id
                        && u.kind == UnitKind::Worker
                        && u.movement == 0
                        && u.at == project.tile.at
                })
            {
                return Err(format!("invalid saved project for worker {}", id.0));
            }
        }
        for delivery in &self.pending {
            if delivery.count == 0
                || !map.size.contains(delivery.at)
                || !delivery.kind.same_slot(UnitKind::Worker)
            {
                return Err(format!("invalid saved delivery at {}", delivery.at));
            }
        }
        Ok(())
    }

    pub(crate) fn enqueue(&mut self, at: Hex, kind: UnitKind, count: u32) {
        if count > 0 {
            self.pending.push_back(Delivery { at, kind, count });
        }
    }

    pub(crate) fn deliver(&mut self, view: &MapView) -> Vec<Unit> {
        let mut spawned = Vec::new();
        if self.pending.is_empty() {
            return spawned;
        }
        let occupied: BTreeSet<_> = view
            .units
            .iter()
            .filter(|u| u.kind.same_slot(UnitKind::Settler))
            .map(|u| u.at)
            .chain(view.contacts.iter().map(|u| u.at))
            .collect();
        let mut available: Vec<_> = view
            .visible
            .iter()
            .copied()
            .filter(|at| {
                !occupied.contains(at) && view.tiles[at].tile.terrain.land_cost().is_some()
            })
            .collect();
        while let Some(delivery) = self.pending.front_mut() {
            let Some((index, _)) = available
                .iter()
                .enumerate()
                .min_by_key(|&(_, at)| (at.distance(delivery.at), *at))
            else {
                break;
            };
            let at = available.swap_remove(index);
            while self.starting_ids.contains(&UnitId(self.next_id)) {
                self.next_id += 1;
            }
            spawned.push(Unit {
                id: UnitId(self.next_id),
                at,
                kind: delivery.kind,
                movement: delivery.kind.allowance(),
            });
            self.next_id += 1;
            delivery.count -= 1;
            if delivery.count == 0 {
                self.pending.pop_front();
            }
        }
        spawned
    }

    pub(crate) fn start(
        &mut self,
        unit: &mut Unit,
        improvement: Improvement,
        rules: &Rules,
        cities: &[City],
        effects: &Effects,
    ) -> Result<Project, Refusal> {
        if unit.kind != UnitKind::Worker {
            return Err(Refusal::NotWorker(unit.id));
        }
        let at = unit.at;
        if unit.movement == 0 {
            return Err(Refusal::InsufficientMovement(at));
        }
        if !cities
            .iter()
            .any(|city| city.at != at && city.territory.contains(&at))
        {
            return Err(Refusal::NotWorkable(at));
        }
        let tile = rules.tile(at);
        if tile.improvement.is_some() {
            return Err(Refusal::AlreadyImproved(at));
        }
        let id = improvement.id();
        let Some(Source::Improvement { terrain, rounds }) =
            rules.content.entries.get(id).map(|entry| &entry.source)
        else {
            return Err(Refusal::UnavailableImprovement);
        };
        effects.require_unlock(&rules.content, id)?;
        if tile.terrain != *terrain {
            return Err(Refusal::WrongTerrain(at));
        }
        let project = Project {
            worker: unit.id,
            tile: rules
                .improved_tile(tile, improvement)
                .ok_or(Refusal::YieldLimit(at))?,
            remaining: rounds.get(),
        };
        unit.movement = 0;
        self.projects.insert(unit.id, project);
        Ok(project)
    }

    pub(crate) fn advance_projects(&mut self) -> Vec<TileDefinition> {
        let mut improved = Vec::new();
        self.projects.retain(|_, project| {
            project.remaining -= 1;
            if project.remaining == 0 {
                improved.push(project.tile);
            }
            project.remaining != 0
        });
        improved
    }
}
