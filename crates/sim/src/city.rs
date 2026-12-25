use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::definition::{Rules, Yields};
use crate::hex::Hex;
use crate::{Effects, Ledger, LedgerLine, Output, Quantity};

pub(crate) const WORK_RADIUS: u16 = 3;
const FOOD_PER_CITIZEN: i64 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CityId(pub u32);

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CityReport {
    pub city: CityId,
    pub ledger: Ledger,
    pub food_surplus: Quantity,
    pub food_stored: Quantity,
    pub population: u32,
    pub production_added: Quantity,
    pub production_lost: Quantity,
    pub production_stored: Quantity,
    pub completed: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CityView {
    pub city: CityId,
    pub at: Hex,
    pub population: u32,
    pub output: Output,
    pub sources: Vec<LedgerLine>,
    pub food_surplus: Quantity,
    pub food_stored: Quantity,
    pub food_to_grow: Quantity,
    pub worked_tiles: Vec<Hex>,
    pub locked_tiles: Vec<Hex>,
    pub queue: Vec<String>,
    pub progress: BTreeMap<String, Quantity>,
    pub production_overflow: Quantity,
    pub buildings: BTreeSet<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct City {
    pub(crate) id: CityId,
    pub(crate) at: Hex,
    population: u32,
    food_stored: Quantity,
    locked_tiles: Vec<Hex>,
    pub(crate) queue: Vec<String>,
    progress: BTreeMap<String, Quantity>,
    production_overflow: Quantity,
}

struct ProductionResult {
    added: Quantity,
    lost: Quantity,
    stored: Quantity,
    completed: Option<String>,
}

impl City {
    pub(crate) fn new(id: CityId, at: Hex) -> Self {
        City {
            id,
            at,
            population: 1,
            food_stored: Quantity::ZERO,
            locked_tiles: Vec::new(),
            queue: Vec::new(),
            progress: BTreeMap::new(),
            production_overflow: Quantity::ZERO,
        }
    }

    pub(crate) fn has_locked(&self, tile: Hex) -> bool {
        self.locked_tiles.contains(&tile)
    }

    pub(crate) fn lock(&mut self, tile: Hex) {
        self.locked_tiles.push(tile);
        self.release_surplus_locks();
    }

    pub(crate) fn output(
        &self,
        rules: &Rules,
        effects: &Effects,
        round: u32,
    ) -> (Ledger, Vec<Hex>) {
        let worked = self.worked_tiles(rules);
        let tiles = worked
            .iter()
            .map(|&tile| rules.yields_at(tile))
            .chain([(rules.city_center, None)]);
        let ledger = effects.ledger(&rules.content, self.id, round, tiles);
        (ledger, worked)
    }

    pub(crate) fn settle(&mut self, ledger: Ledger, rules: &Rules) -> CityReport {
        let food_surplus = self.food_surplus(ledger.total);
        self.feed(food_surplus);
        let production = self.produce(ledger.total.production, rules);
        CityReport {
            city: self.id,
            ledger,
            food_surplus,
            food_stored: self.food_stored,
            population: self.population,
            production_added: production.added,
            production_lost: production.lost,
            production_stored: production.stored,
            completed: production.completed,
        }
    }

    pub(crate) fn view(&self, rules: &Rules, effects: &Effects, round: u32) -> CityView {
        let (ledger, worked_tiles) = self.output(rules, effects, round);
        CityView {
            city: self.id,
            at: self.at,
            population: self.population,
            output: ledger.total,
            sources: ledger.lines,
            food_surplus: self.food_surplus(ledger.total),
            food_stored: self.food_stored,
            food_to_grow: Quantity::whole(food_to_grow(self.population)),
            worked_tiles,
            locked_tiles: self.locked_tiles.clone(),
            queue: self.queue.clone(),
            progress: self.progress.clone(),
            production_overflow: self.production_overflow,
            buildings: effects.buildings(self.id).clone(),
        }
    }

    fn worked_tiles(&self, rules: &Rules) -> Vec<Hex> {
        let mut unlocked: Vec<Hex> = rules
            .size
            .hexes_within(self.at, WORK_RADIUS)
            .filter(|tile| *tile != self.at && !self.has_locked(*tile))
            .collect();
        unlocked.sort_by_key(|tile| {
            let Yields {
                food,
                production,
                gold,
            } = rules.yields_at(*tile).0;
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

    fn food_surplus(&self, output: Output) -> Quantity {
        output.food - Quantity::whole(FOOD_PER_CITIZEN * i64::from(self.population))
    }

    fn feed(&mut self, surplus: Quantity) {
        let balance = self.food_stored + surplus;
        let cost = Quantity::whole(food_to_grow(self.population));
        if balance >= cost {
            self.population += 1;
            self.food_stored = balance - cost;
        } else if balance >= Quantity::ZERO {
            self.food_stored = balance;
        } else {
            self.food_stored = Quantity::ZERO;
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

    fn produce(&mut self, production: Quantity, rules: &Rules) -> ProductionResult {
        let current = self
            .queue
            .first()
            .and_then(|item| Some((item.clone(), rules.building_cost(item)?)));
        let Some((item, cost)) = current else {
            return ProductionResult {
                added: Quantity::ZERO,
                lost: production,
                stored: self.production_overflow,
                completed: None,
            };
        };

        let overflow = std::mem::take(&mut self.production_overflow);
        let progress = self.progress.remove(&item).unwrap_or_default() + overflow + production;
        if progress < cost {
            self.progress.insert(item, progress);
            return ProductionResult {
                added: production,
                lost: Quantity::ZERO,
                stored: progress,
                completed: None,
            };
        }

        self.queue.remove(0);
        self.production_overflow = progress - cost;
        ProductionResult {
            added: production,
            lost: Quantity::ZERO,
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
