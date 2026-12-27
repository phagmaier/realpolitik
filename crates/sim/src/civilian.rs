use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::city::City;
use crate::definition::Rules;
use crate::{
    CityId, Content, Effects, Hex, Improved, Improvement, MapView, Moves, Observation, Refusal,
    Rulebook, TileDefinition, Unit, UnitId, UnitKind,
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Delivery {
    pub at: Hex,
    pub kind: UnitKind,
    pub count: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supplied_by: Option<CityId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Project {
    pub worker: UnitId,
    pub at: Hex,
    pub improvement: Improvement,
    pub remaining: u16,
}

#[derive(Clone, Copy)]
pub(crate) enum Ground {
    Own,
    Center,
    Unowned,
    Foreign,
}

impl MapView {
    pub(crate) fn ground<'a>(
        &self,
        at: Hex,
        own: impl IntoIterator<Item = (Hex, &'a BTreeSet<Hex>)>,
    ) -> Ground {
        let mut own = own.into_iter();
        let seen = self.tiles.get(&at);
        match own.find(|(_, territory)| territory.contains(&at)) {
            Some((center, _)) if center == at => Ground::Center,
            Some(_) => Ground::Own,
            None if seen.is_some_and(|seen| seen.foreign_owner.is_some()) => Ground::Foreign,
            None => Ground::Unowned,
        }
    }
}

fn plan_improvement(
    unit: &Unit,
    improvement: Improvement,
    tile: TileDefinition,
    ground: Ground,
    book: &Rulebook,
    effects: &Effects,
) -> Result<Project, Refusal> {
    if unit.kind != UnitKind::Worker {
        return Err(Refusal::NotWorker(unit.id));
    }
    if unit.movement == Moves::ZERO {
        return Err(Refusal::InsufficientMovement(unit.at));
    }
    match (ground, book.is_road(improvement)) {
        (Ground::Own, _) | (Ground::Center | Ground::Unowned, true) => {}
        (Ground::Foreign, true) => return Err(Refusal::ForeignLand(unit.at)),
        (_, false) => return Err(Refusal::NotWorkable(unit.at)),
    }
    let (_, remaining) = book.improve(tile, improvement, effects)?;
    Ok(Project {
        worker: unit.id,
        at: unit.at,
        improvement,
        remaining,
    })
}

impl Observation {
    pub fn preview_improvement(
        &self,
        book: &Rulebook,
        worker: UnitId,
        improvement: Improvement,
    ) -> Result<Project, Refusal> {
        let unit = self.map.unit(worker).ok_or(Refusal::NoSuchUnit(worker))?;
        let cities = self.cities.iter().map(|city| (city.at, &city.territory));
        let ground = self.map.ground(unit.at, cities);
        let tile = self.map.tiles[&unit.at].tile;
        plan_improvement(unit, improvement, tile, ground, book, &self.effects)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Civilians {
    pub(crate) projects: BTreeMap<UnitId, Project>,
    pub(crate) pending: VecDeque<Delivery>,
    starting_ids: BTreeSet<UnitId>,
    next_id: u32,
}

fn open_places(view: &MapView, kind: UnitKind) -> Vec<Hex> {
    let own = view.units.iter().filter(|unit| unit.kind.same_slot(kind));
    let occupied: BTreeSet<_> = own
        .map(|unit| unit.at)
        .chain(view.contacts.iter().map(|unit| unit.at))
        .collect();
    let is_open = |at: &Hex| {
        let tile = view.tiles[at].tile;
        tile.terrain.land_cost().is_some() && !tile.ruins && !occupied.contains(at)
    };
    view.visible.iter().copied().filter(is_open).collect()
}

fn take_nearest(places: &mut Vec<Hex>, to: Hex) -> Option<Hex> {
    let (index, _) = places
        .iter()
        .enumerate()
        .min_by_key(|&(_, at)| (at.distance(to), *at))?;
    Some(places.swap_remove(index))
}

pub(crate) fn nearest_place(view: &MapView, kind: UnitKind, to: Hex) -> Option<Hex> {
    take_nearest(&mut open_places(view, kind), to)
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

    pub(crate) fn validate(
        &self,
        map: &MapView,
        book: &Rulebook,
        cities: &[City],
    ) -> Result<(), String> {
        let is_supplied = |kind, trained: bool, by: Option<CityId>| {
            let needs_a_city = trained && book.content.needed_by(kind).is_some();
            by.is_some() == needs_a_city
                && by.is_none_or(|id| cities.iter().any(|city| city.id == id))
        };
        let mut ids = BTreeSet::new();
        for unit in &map.units {
            let trained = !self.starting_ids.contains(&unit.id);
            if !ids.insert(unit.id)
                || !map.size.contains(unit.at)
                || unit.movement > unit.kind.allowance()
                || (unit.id.0 >= self.next_id && trained)
                || !is_supplied(unit.kind, trained, unit.supplied_by)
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
                        && u.movement == Moves::ZERO
                        && u.at == project.at
                })
            {
                return Err(format!("invalid saved project for worker {}", id.0));
            }
        }
        for delivery in &self.pending {
            let could_be_made = delivery.kind == UnitKind::Worker
                || (delivery.count == 1 && book.content.trains(delivery.kind));
            if delivery.count == 0
                || !could_be_made
                || !map.size.contains(delivery.at)
                || !is_supplied(delivery.kind, true, delivery.supplied_by)
            {
                return Err(format!("invalid saved delivery at {}", delivery.at));
            }
        }
        Ok(())
    }

    pub(crate) fn enqueue_workers(&mut self, at: Hex, count: u32) {
        if count > 0 {
            self.pending.push_back(Delivery {
                at,
                kind: UnitKind::Worker,
                count,
                supplied_by: None,
            });
        }
    }

    pub(crate) fn enqueue_trained(&mut self, city: &City, kind: UnitKind, content: &Content) {
        self.pending.push_back(Delivery {
            at: city.at,
            kind,
            count: 1,
            supplied_by: content.needed_by(kind).map(|_| city.id),
        });
    }

    fn new_id(&mut self) -> UnitId {
        while self.starting_ids.contains(&UnitId(self.next_id)) {
            self.next_id += 1;
        }
        self.next_id += 1;
        UnitId(self.next_id - 1)
    }

    pub(crate) fn hire(&mut self, kind: UnitKind, at: Hex, supplied_by: Option<CityId>) -> Unit {
        Unit {
            id: self.new_id(),
            at,
            kind,
            movement: Moves::ZERO,
            supplied_by,
        }
    }

    pub(crate) fn deliver(&mut self, view: &MapView) -> Vec<Unit> {
        let mut spawned = Vec::new();
        let mut waiting = VecDeque::new();
        let mut open = Vec::<(UnitKind, Vec<Hex>)>::new();
        for mut delivery in std::mem::take(&mut self.pending) {
            let slot = open
                .iter()
                .position(|(kind, _)| kind.same_slot(delivery.kind));
            let slot = slot.unwrap_or_else(|| {
                open.push((delivery.kind, open_places(view, delivery.kind)));
                open.len() - 1
            });
            let places = &mut open[slot].1;
            while delivery.count > 0
                && let Some(at) = take_nearest(places, delivery.at)
            {
                spawned.push(Unit {
                    id: self.new_id(),
                    at,
                    kind: delivery.kind,
                    movement: delivery.kind.allowance(),
                    supplied_by: delivery.supplied_by,
                });
                delivery.count -= 1;
            }
            if delivery.count > 0 {
                waiting.push_back(delivery);
            }
        }
        self.pending = waiting;
        spawned
    }

    pub(crate) fn start(
        &mut self,
        unit: &mut Unit,
        improvement: Improvement,
        ground: Ground,
        rules: &Rules,
        effects: &Effects,
    ) -> Result<Project, Refusal> {
        let tile = rules.tile(unit.at);
        let project = plan_improvement(unit, improvement, tile, ground, &rules.book, effects)?;
        unit.movement = Moves::ZERO;
        self.projects.insert(unit.id, project);
        Ok(project)
    }

    pub(crate) fn advance_projects(&mut self) -> Vec<Improved> {
        let mut improved = Vec::new();
        self.projects.retain(|_, project| {
            project.remaining -= 1;
            if project.remaining == 0 {
                improved.push(Improved {
                    at: project.at,
                    improvement: project.improvement,
                });
            }
            project.remaining != 0
        });
        improved
    }
}
