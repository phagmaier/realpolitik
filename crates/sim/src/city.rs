use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::iter::Sum;

use serde::{Deserialize, Serialize};

use crate::definition::{Rules, Yields};
use crate::hex::Hex;

pub(crate) const WORK_RADIUS: u16 = 3;
const FOOD_PER_CITIZEN: i64 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CityId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Output {
    pub food: i64,
    pub production: i64,
    pub gold: i64,
}

impl Sum<Yields> for Output {
    fn sum<I: Iterator<Item = Yields>>(sources: I) -> Self {
        let nothing = Output {
            food: 0,
            production: 0,
            gold: 0,
        };
        sources.fold(nothing, |total, source| Output {
            food: total.food + i64::from(source.food),
            production: total.production + i64::from(source.production),
            gold: total.gold + i64::from(source.gold),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CityReport {
    pub city: CityId,
    pub food_surplus: i64,
    pub food_stored: i64,
    pub population: u32,
    pub production_added: i64,
    pub production_lost: i64,
    pub production_stored: i64,
    pub completed: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CityView {
    pub city: CityId,
    pub at: Hex,
    pub population: u32,
    pub output: Output,
    pub food_surplus: i64,
    pub food_stored: i64,
    pub food_to_grow: i64,
    pub worked_tiles: Vec<Hex>,
    pub locked_tiles: Vec<Hex>,
    pub queue: Vec<String>,
    pub progress: BTreeMap<String, i64>,
    pub production_overflow: i64,
    pub buildings: BTreeSet<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct City {
    pub(crate) id: CityId,
    pub(crate) at: Hex,
    population: u32,
    food_stored: i64,
    locked_tiles: Vec<Hex>,
    pub(crate) queue: Vec<String>,
    progress: BTreeMap<String, i64>,
    production_overflow: i64,
    pub(crate) buildings: BTreeSet<String>,
}

struct ProductionResult {
    added: i64,
    lost: i64,
    stored: i64,
    completed: Option<String>,
}

impl City {
    pub(crate) fn new(id: CityId, at: Hex) -> Self {
        City {
            id,
            at,
            population: 1,
            food_stored: 0,
            locked_tiles: Vec::new(),
            queue: Vec::new(),
            progress: BTreeMap::new(),
            production_overflow: 0,
            buildings: BTreeSet::new(),
        }
    }

    pub(crate) fn has_locked(&self, tile: Hex) -> bool {
        self.locked_tiles.contains(&tile)
    }

    pub(crate) fn lock(&mut self, tile: Hex) {
        self.locked_tiles.push(tile);
        self.release_surplus_locks();
    }

    pub(crate) fn output(&self, rules: &Rules) -> Output {
        self.worked_tiles(rules)
            .into_iter()
            .map(|tile| rules.yields_at(tile))
            .chain([rules.city_center])
            .sum()
    }

    pub(crate) fn settle(&mut self, output: Output, rules: &Rules) -> CityReport {
        let food_surplus = self.food_surplus(output);
        self.feed(food_surplus);
        let production = self.produce(output.production, rules);
        CityReport {
            city: self.id,
            food_surplus,
            food_stored: self.food_stored,
            population: self.population,
            production_added: production.added,
            production_lost: production.lost,
            production_stored: production.stored,
            completed: production.completed,
        }
    }

    pub(crate) fn view(&self, rules: &Rules) -> CityView {
        let output = self.output(rules);
        CityView {
            city: self.id,
            at: self.at,
            population: self.population,
            output,
            food_surplus: self.food_surplus(output),
            food_stored: self.food_stored,
            food_to_grow: food_to_grow(self.population),
            worked_tiles: self.worked_tiles(rules),
            locked_tiles: self.locked_tiles.clone(),
            queue: self.queue.clone(),
            progress: self.progress.clone(),
            production_overflow: self.production_overflow,
            buildings: self.buildings.clone(),
        }
    }

    fn worked_tiles(&self, rules: &Rules) -> Vec<Hex> {
        let mut unlocked: Vec<Hex> = rules
            .hexes_within(self.at, WORK_RADIUS)
            .filter(|tile| *tile != self.at && !self.has_locked(*tile))
            .collect();
        unlocked.sort_by_key(|tile| {
            let Yields {
                food,
                production,
                gold,
            } = rules.yields_at(*tile);
            let total = u64::from(food) + u64::from(production) + u64::from(gold);
            (Reverse((total, food, production)), *tile)
        });
        self.locked_tiles
            .iter()
            .copied()
            .chain(unlocked)
            .take(self.population as usize)
            .collect()
    }

    fn food_surplus(&self, output: Output) -> i64 {
        output.food - FOOD_PER_CITIZEN * i64::from(self.population)
    }

    fn feed(&mut self, surplus: i64) {
        let balance = self.food_stored + surplus;
        let cost = food_to_grow(self.population);
        if balance >= cost {
            self.population += 1;
            self.food_stored = balance - cost;
        } else if balance >= 0 {
            self.food_stored = balance;
        } else {
            self.food_stored = 0;
            self.population = (self.population - 1).max(1);
            self.release_surplus_locks();
        }
    }

    fn release_surplus_locks(&mut self) {
        let surplus = self
            .locked_tiles
            .len()
            .saturating_sub(self.population as usize);
        self.locked_tiles.drain(..surplus);
    }

    fn produce(&mut self, production: i64, rules: &Rules) -> ProductionResult {
        let current = self
            .queue
            .first()
            .and_then(|item| Some((item.clone(), rules.building_cost(item)?)));
        let Some((item, cost)) = current else {
            return ProductionResult {
                added: 0,
                lost: production,
                stored: self.production_overflow,
                completed: None,
            };
        };

        let overflow = std::mem::take(&mut self.production_overflow);
        let progress = self.progress.remove(&item).unwrap_or(0) + overflow + production;
        if progress < cost {
            self.progress.insert(item, progress);
            return ProductionResult {
                added: production,
                lost: 0,
                stored: progress,
                completed: None,
            };
        }

        self.queue.remove(0);
        self.buildings.insert(item.clone());
        self.production_overflow = progress - cost;
        ProductionResult {
            added: production,
            lost: 0,
            stored: self.production_overflow,
            completed: Some(item),
        }
    }
}

fn food_to_grow(population: u32) -> i64 {
    let beyond_first = i64::from(population) - 1;
    12 + 8 * beyond_first + beyond_first * beyond_first
}

#[cfg(test)]
mod tests {
    use super::food_to_grow;

    #[test]
    fn growth_costs_match_the_published_sizes() {
        assert_eq!(
            [1, 2, 3, 4, 5, 10, 20].map(food_to_grow),
            [12, 21, 32, 45, 60, 165, 525]
        );
    }
}
