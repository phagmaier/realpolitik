use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::content::Source;
use crate::definition::Rules;
use crate::hex::Hex;
use crate::{Effects, Ledger, LedgerLine, MapView, Output, Quantity, UnitKind};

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
    pub claimed: Option<Hex>,
    pub culture_stored: Quantity,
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
    pub territory: BTreeSet<Hex>,
    pub culture_stored: Quantity,
    pub claim_cost: Quantity,
    pub purchase_cost: Quantity,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct City {
    pub(crate) id: CityId,
    pub(crate) at: Hex,
    pub(crate) territory: BTreeSet<Hex>,
    claims: u32,
    culture_stored: Quantity,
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

fn unclaimed(tile: Hex, view: &MapView, cities: &[City]) -> bool {
    !view.borders.iter().any(|&(at, _)| at == tile)
        && !cities.iter().any(|city| city.territory.contains(&tile))
}

impl City {
    pub(crate) fn new(id: CityId, at: Hex, view: &MapView, cities: &[City]) -> Self {
        let territory = view
            .size
            .hexes_within(at, 1)
            .filter(|tile| unclaimed(*tile, view, cities))
            .collect();
        City {
            id,
            at,
            territory,
            claims: 0,
            culture_stored: Quantity::ZERO,
            population: 1,
            food_stored: Quantity::ZERO,
            locked_tiles: Vec::new(),
            queue: Vec::new(),
            progress: BTreeMap::new(),
            production_overflow: Quantity::ZERO,
        }
    }

    pub(crate) fn can_train(&self, source: &Source) -> bool {
        self.population >= 4
            || !matches!(
                source,
                Source::Training {
                    unit: UnitKind::Settler,
                    ..
                }
            )
    }

    pub(crate) fn can_claim(&self, tile: Hex, view: &MapView, cities: &[City]) -> bool {
        view.size.contains(tile)
            && self.at.distance(tile) <= u32::from(WORK_RADIUS)
            && unclaimed(tile, view, cities)
            && view
                .size
                .neighbors(tile)
                .any(|at| self.territory.contains(&at))
    }

    fn claim_cost(&self) -> Quantity {
        Quantity::whole(8 + 4 * i64::from(self.claims))
    }

    pub(crate) fn purchase_cost(&self) -> Quantity {
        Quantity::whole(16 + 4 * i64::from(self.claims))
    }

    pub(crate) fn claim(&mut self, tile: Hex) {
        self.territory.insert(tile);
        self.claims += 1;
    }

    pub(crate) fn next_claim(
        &self,
        culture: Quantity,
        rules: &Rules,
        view: &MapView,
        cities: &[City],
    ) -> Option<Hex> {
        if self.culture_stored + culture < self.claim_cost() {
            return None;
        }
        rules
            .size
            .hexes_within(self.at, WORK_RADIUS)
            .filter(|&tile| self.can_claim(tile, view, cities))
            .min_by_key(|&tile| tile_rank(rules, tile))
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

    pub(crate) fn settle(
        &mut self,
        ledger: Ledger,
        rules: &Rules,
        claimed: Option<Hex>,
    ) -> CityReport {
        let food_surplus = self.food_surplus(ledger.total);
        self.feed(food_surplus);
        let production = self.produce(ledger.total.production, rules);
        self.culture_stored = self.culture_stored + ledger.total.culture;
        if let Some(tile) = claimed {
            self.culture_stored = self.culture_stored - self.claim_cost();
            self.claim(tile);
        }
        CityReport {
            city: self.id,
            claimed,
            culture_stored: self.culture_stored,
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
            territory: self.territory.clone(),
            culture_stored: self.culture_stored,
            claim_cost: self.claim_cost(),
            purchase_cost: self.purchase_cost(),
        }
    }

    fn worked_tiles(&self, rules: &Rules) -> Vec<Hex> {
        let mut unlocked: Vec<Hex> = self
            .territory
            .iter()
            .copied()
            .filter(|tile| *tile != self.at && !self.has_locked(*tile))
            .collect();
        unlocked.sort_unstable_by_key(|&tile| tile_rank(rules, tile));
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
            .filter(|id| self.can_train(&rules.content.entries[*id].source));
        let Some(item) = current else {
            return ProductionResult {
                added: Quantity::ZERO,
                lost: production,
                stored: self.production_overflow,
                completed: None,
            };
        };

        let cost = rules.production_cost(item).unwrap();
        let overflow = std::mem::take(&mut self.production_overflow);
        let progress = self.progress.entry(item.clone()).or_default();
        *progress = *progress + overflow + production;
        let progress = *progress;
        if progress < cost {
            return ProductionResult {
                added: production,
                lost: Quantity::ZERO,
                stored: progress,
                completed: None,
            };
        }

        let item = self.queue.remove(0);
        self.progress.remove(&item);
        if matches!(
            rules.content.entries[&item].source,
            Source::Training {
                unit: UnitKind::Settler,
                ..
            }
        ) {
            self.population -= 1;
            self.release_surplus_locks();
        }
        self.production_overflow = progress - cost;
        ProductionResult {
            added: production,
            lost: Quantity::ZERO,
            stored: self.production_overflow,
            completed: Some(item),
        }
    }
}

fn tile_rank(rules: &Rules, at: Hex) -> (Reverse<(u64, u32, u32)>, Hex) {
    let y = rules.tile(at).yields;
    let total = [y.food, y.production, y.gold, y.science, y.culture]
        .into_iter()
        .map(u64::from)
        .sum();
    (Reverse((total, y.food, y.production)), at)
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
