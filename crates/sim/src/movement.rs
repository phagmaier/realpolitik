use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap};

use serde::Serialize;

use crate::{Event, Hex, MapSize, MapView, Moves, Refusal, Terrain, Unit, UnitId, World};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct MovePreview {
    pub at: Hex,
    pub cost: Moves,
    pub uncertain: bool,
}

impl MovePreview {
    fn start(unit: Unit) -> Self {
        Self {
            at: unit.at,
            cost: Moves::ZERO,
            uncertain: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Arrival {
    turns: u32,
    spent: Moves,
    uncertain: bool,
}

#[derive(Clone, Copy, Debug, Default)]
struct Cell {
    arrival: Option<(Arrival, Hex)>,
    entry: Option<u8>,
    visible: bool,
    crowded: bool,
    road: bool,
    crossings: u8,
}

fn step_cost(entry: u8, crosses_river: bool, follows_road: bool) -> Moves {
    if follows_road && !crosses_river {
        Moves::HALF
    } else {
        Moves::whole(entry + u8::from(crosses_river))
    }
}

const PAGE_LEN: usize = 8192;

#[derive(Clone, Debug)]
pub struct Journeys {
    start: Hex,
    size: MapSize,
    pages: Vec<Vec<Cell>>,
}

impl Journeys {
    fn new(map: &MapView, unit: Unit, last_turn: u32, closed: &BTreeSet<Hex>) -> Self {
        let size = map.size;
        let area = usize::from(size.columns.get()) * usize::from(size.rows.get());
        let mut paths = Self {
            start: unit.at,
            size,
            pages: vec![Vec::new(); area.div_ceil(PAGE_LEN)],
        };
        let radius = if last_turn == 0 {
            u16::from(unit.movement.most_steps())
        } else {
            u16::MAX
        };
        let first = Hex {
            column: unit.at.column.saturating_sub(radius),
            row: 0,
        };
        let last = Hex {
            column: unit.at.column.saturating_add(radius),
            row: u16::MAX,
        };
        for (&at, seen) in map.tiles.range(first..=last) {
            if size.contains(at) {
                let cell = paths.cell_mut(at);
                cell.entry = seen.tile.terrain.land_cost();
                cell.road = seen.tile.has_road();
            }
        }
        for &at in map.visible.range(first..=last) {
            paths.cell_mut(at).visible = true;
        }
        for other in &map.units {
            if other.id != unit.id && other.kind.same_slot(unit.kind) {
                paths.cell_mut(other.at).crowded = true;
            }
        }
        let foreign = map.contacts.iter().map(|other| other.at);
        for at in foreign.chain(closed.iter().copied()) {
            if size.contains(at) {
                paths.cell_mut(at).entry = None;
            }
        }
        for &[a, b] in map.rivers.range([first, first]..=[last, last]) {
            for (from, to) in [(a, b), (b, a)] {
                if size.contains(from)
                    && let Some(side) = size.neighbors(from).position(|at| at == to)
                {
                    paths.cell_mut(from).crossings |= 1 << side;
                }
            }
        }
        paths
    }

    fn index(&self, at: Hex) -> usize {
        usize::from(at.column) * usize::from(self.size.rows.get()) + usize::from(at.row)
    }

    fn cell_mut(&mut self, at: Hex) -> &mut Cell {
        let index = self.index(at);
        let page = &mut self.pages[index / PAGE_LEN];
        if page.is_empty() {
            let area = usize::from(self.size.columns.get()) * usize::from(self.size.rows.get());
            let plain = Cell {
                entry: Terrain::default().land_cost(),
                ..Cell::default()
            };
            page.resize(PAGE_LEN.min(area - index / PAGE_LEN * PAGE_LEN), plain);
        }
        &mut page[index % PAGE_LEN]
    }

    fn arrival(&self, at: Hex) -> Option<(Arrival, Hex)> {
        if !self.size.contains(at) {
            return None;
        }
        let index = self.index(at);
        self.pages[index / PAGE_LEN].get(index % PAGE_LEN)?.arrival
    }

    fn reached(&self) -> impl Iterator<Item = (Hex, Arrival)> {
        let rows = usize::from(self.size.rows.get());
        self.pages
            .iter()
            .enumerate()
            .flat_map(move |(page, cells)| {
                cells.iter().enumerate().filter_map(move |(offset, cell)| {
                    let (arrival, _) = cell.arrival?;
                    let index = page * PAGE_LEN + offset;
                    let at = Hex {
                        column: (index / rows) as u16,
                        row: (index % rows) as u16,
                    };
                    Some((at, arrival))
                })
            })
    }

    pub fn turns(&self, to: Hex) -> Option<u32> {
        self.arrival(to).map(|(arrival, _)| arrival.turns)
    }

    pub fn spent_on_arrival(&self, to: Hex) -> Option<Moves> {
        self.arrival(to).map(|(arrival, _)| arrival.spent)
    }

    pub fn is_uncertain(&self, to: Hex) -> bool {
        self.arrival(to)
            .is_some_and(|(arrival, _)| arrival.uncertain)
    }

    pub fn destinations(&self) -> impl Iterator<Item = (Hex, u32)> {
        self.reached().map(|(at, arrival)| (at, arrival.turns))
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
            let Some((arrival, from)) = self.arrival(at) else {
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
    pub fn unit(&self, id: UnitId) -> Option<&Unit> {
        self.units.iter().find(|unit| unit.id == id)
    }

    pub(crate) fn unit_index(&self, id: UnitId) -> Result<usize, Refusal> {
        self.units
            .iter()
            .position(|unit| unit.id == id)
            .ok_or(Refusal::NoSuchUnit(id))
    }

    fn entry_cost(&self, from: Hex, at: Hex) -> Result<Moves, Refusal> {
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
        let has_road = |at| self.tiles.get(&at).is_some_and(|seen| seen.tile.has_road());
        let follows_road = has_road(from) && has_road(at);
        Ok(step_cost(entry, self.rivers.contains(&edge), follows_road))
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
            .search(unit, 0, &BTreeSet::new())
            .reached()
            .filter(|&(at, _)| at != unit.at)
            .map(|(at, arrival)| MovePreview {
                at,
                cost: arrival.spent,
                uncertain: arrival.uncertain,
            })
            .collect())
    }

    pub fn journeys(&self, unit: Unit) -> Journeys {
        self.journeys_avoiding(unit, &BTreeSet::new())
    }

    pub fn journeys_avoiding(&self, unit: Unit, closed: &BTreeSet<Hex>) -> Journeys {
        self.search(unit, u32::MAX, closed)
    }

    pub fn journeys_to(
        &self,
        unit: Unit,
        to: Hex,
        closed: &BTreeSet<Hex>,
    ) -> Result<Journeys, Refusal> {
        if !self.size.contains(to) {
            return Err(Refusal::OffTheMap(to));
        }
        if to == unit.at {
            return Err(Refusal::AlreadyThere);
        }
        let journeys = self.journeys_avoiding(unit, closed);
        if journeys.turns(to).is_some() {
            Ok(journeys)
        } else {
            Err(self.obstacle(unit, to, closed))
        }
    }

    fn obstacle(&self, unit: Unit, to: Hex, closed: &BTreeSet<Hex>) -> Refusal {
        let known = self.tiles.get(&to);
        if known.is_some_and(|seen| seen.tile.terrain.land_cost().is_none()) {
            return Refusal::Impassable(to);
        }
        let without_contacts = MapView {
            contacts: Vec::new(),
            ..self.clone()
        };
        let route = without_contacts.journeys(unit).route(to);
        let met =
            |at: &Hex| closed.contains(at) || self.contacts.iter().any(|other| other.at == *at);
        route
            .into_iter()
            .find(met)
            .map_or(Refusal::NoKnownWay(to), Refusal::Occupied)
    }

    fn search(&self, unit: Unit, last_turn: u32, closed: &BTreeSet<Hex>) -> Journeys {
        let mut paths = Journeys::new(self, unit, last_turn, closed);
        let start = Arrival {
            turns: 0,
            spent: Moves::ZERO,
            uncertain: false,
        };
        paths.cell_mut(unit.at).arrival = Some((start, unit.at));
        let mut pending = BinaryHeap::from([Reverse((start, unit.at))]);
        while let Some(Reverse((now, from))) = pending.pop() {
            let source = paths.cell_mut(from);
            if source.arrival.unwrap().0 != now {
                continue;
            }
            let (crossings, leaves_road) = (source.crossings, source.road);
            let first_turn = now.turns == 0;
            let allowance = if first_turn {
                unit.movement
            } else {
                unit.kind.allowance()
            };
            for (side, to) in self.size.neighbors(from).enumerate() {
                let cell = paths.cell_mut(to);
                let Some(entry) = cell.entry else {
                    continue;
                };
                let crosses_river = (crossings >> side) & 1 == 1;
                let cost = step_cost(entry, crosses_river, leaves_road && cell.road);
                let spent = now.spent + cost;
                let continues = spent <= allowance && !(first_turn && cell.crowded);
                let next = Arrival {
                    turns: now.turns + u32::from(!continues),
                    spent: if continues { spent } else { cost },
                    uncertain: now.uncertain || !cell.visible,
                };
                if next.turns > last_turn || cell.arrival.is_some_and(|(known, _)| known <= next) {
                    continue;
                }
                cell.arrival = Some((next, from));
                pending.push(Reverse((next, to)));
            }
        }
        paths
    }
}

impl World {
    pub(crate) fn move_unit(
        &mut self,
        id: UnitId,
        path: &[Hex],
        mut visited: impl FnMut(&World, Hex, Unit),
    ) -> Result<Vec<Event>, Refusal> {
        self.map().preview_move(id, path)?;
        let index = self.map().unit_index(id)?;
        let mut unit = self.map().units[index];
        let initial = unit.movement;
        let mut stopped_before = None;
        let mut searched = Vec::new();
        for &at in path {
            let Ok(step) = self.map().step(unit, MovePreview::start(unit), at) else {
                stopped_before = Some(at);
                break;
            };
            let from = unit.at;
            unit.movement = unit.movement - step.cost;
            unit.at = at;
            self.move_and_reveal(index, unit);
            searched.extend(self.search_ruins(id, at));
            visited(self, from, unit);
        }
        let moved = Event::Moved {
            unit: id,
            at: unit.at,
            spent: initial - unit.movement,
            remaining: unit.movement,
            stopped_before,
        };
        Ok(std::iter::once(moved).chain(searched).collect())
    }
}
