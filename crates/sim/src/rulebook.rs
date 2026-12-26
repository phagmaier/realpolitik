use std::collections::BTreeMap;
use std::num::NonZeroU32;

use serde::Serialize;

use crate::city::assign_citizens;
use crate::content::{Effect, Entry, Kind, Resource, Source};
use crate::research::Discoveries;
use crate::{
    Amount, CityId, CityView, Content, Effects, Hex, Improvement, Ledger, Quantity, Refusal,
    TileDefinition, UnitKind, Yields,
};

#[derive(Clone, Debug)]
pub struct Rulebook {
    pub(crate) content: Content,
    pub(crate) city_center: Yields,
    pub(crate) building_costs: BTreeMap<String, NonZeroU32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProductKind {
    Building,
    Unit(UnitKind),
    Process,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Product<'a> {
    pub id: &'a str,
    pub kind: ProductKind,
    pub cost: Option<Quantity>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unlocked<'a> {
    Building(&'a str),
    Improvement(Improvement),
}

impl TileDefinition {
    fn with(mut self, improvement: Improvement, gains: &[Effect]) -> Result<Self, Refusal> {
        for gain in gains {
            let (Kind::Yield(resource), Amount::Flat(n)) = (&gain.kind, gain.amount) else {
                unreachable!("validated improvement")
            };
            let value = match resource {
                Resource::Food => &mut self.yields.food,
                Resource::Production => &mut self.yields.production,
                Resource::Gold => &mut self.yields.gold,
                Resource::Science => &mut self.yields.science,
                Resource::Culture => &mut self.yields.culture,
            };
            *value = value
                .checked_add(u32::from(n))
                .ok_or(Refusal::YieldLimit(self.at))?;
        }
        self.improvement = Some(improvement);
        Ok(self)
    }
}

impl Rulebook {
    pub fn content(&self) -> &Content {
        &self.content
    }

    pub fn civilization_name(&self, id: &str) -> Option<&str> {
        let civilization = self.content.civilization(id)?;
        Some(&civilization.name)
    }

    pub fn product(&self, id: &str) -> Option<Product<'_>> {
        let (id, entry) = self.content.entries.get_key_value(id)?;
        let (kind, cost) = match &entry.source {
            Source::Building { cost, .. } => (
                ProductKind::Building,
                Some(self.building_costs.get(id).unwrap_or(cost)),
            ),
            Source::Training { unit, cost } => (ProductKind::Unit(*unit), Some(cost)),
            Source::Process => (ProductKind::Process, None),
            _ => return None,
        };
        Some(Product {
            id,
            kind,
            cost: cost.map(|cost| Quantity::whole(i64::from(cost.get()))),
        })
    }

    pub(crate) fn can_train(population: u32, kind: ProductKind) -> bool {
        population >= 4 || kind != ProductKind::Unit(UnitKind::Settler)
    }

    pub(crate) fn check_queue(
        &self,
        queue: &[String],
        city: CityId,
        population: u32,
        already_queued: &[String],
        effects: &Effects,
    ) -> Result<(), Refusal> {
        let copies = |queue: &[String], item| queue.iter().filter(|&other| other == item).count();
        for (index, item) in queue.iter().enumerate() {
            let product = self
                .product(item)
                .ok_or_else(|| Refusal::NoSuchBuilding(item.clone()))?;
            let added = copies(&queue[..=index], item) > copies(already_queued, item);
            if added && !Self::can_train(population, product.kind) {
                return Err(Refusal::TooSmall);
            }
            effects.require_unlock(&self.content, item)?;
            if effects.buildings(city).contains(item) {
                return Err(Refusal::AlreadyBuilt(item.clone()));
            }
            if product.kind == ProductKind::Building && queue[..index].contains(item) {
                return Err(Refusal::QueuedTwice(item.clone()));
            }
            if product.kind == ProductKind::Process && index + 1 != queue.len() {
                return Err(Refusal::NeverFinishes(item.clone()));
            }
        }
        Ok(())
    }

    pub fn products<'a>(
        &'a self,
        city: &'a CityView,
        effects: &'a Effects,
    ) -> impl Iterator<Item = Product<'a>> {
        self.offers(city, effects)
            .filter(|(_, refusal)| refusal.is_none())
            .map(|(product, _)| product)
    }

    pub fn offers<'a>(
        &'a self,
        city: &'a CityView,
        effects: &'a Effects,
    ) -> impl Iterator<Item = (Product<'a>, Option<Refusal>)> {
        self.content.entries.keys().filter_map(|id| {
            let product = self.product(id)?;
            let queue = std::slice::from_ref(id);
            let refusal = self
                .check_queue(queue, city.city, city.population, &[], effects)
                .err();
            Some((product, refusal))
        })
    }

    pub fn turns_to_finish(&self, city: &CityView, id: &str) -> Option<i128> {
        let product = self.product(id)?;
        if !Self::can_train(city.population, product.kind) {
            return None;
        }
        let paid = city.progress.get(id).copied().unwrap_or_default() + city.production_overflow;
        paid.settlements_to(product.cost?, city.output.production)
    }

    pub fn effects(&self, id: &str) -> &[Effect] {
        self.content
            .entries
            .get(id)
            .map_or(&[], |entry| &entry.effects)
    }

    pub fn prerequisites(&self, technology: &str) -> &[String] {
        self.content
            .technology(technology)
            .map_or(&[], |tech| &tech.prerequisites)
    }

    pub fn technologies(&self) -> impl Iterator<Item = &str> {
        self.content
            .entries
            .keys()
            .filter(|id| self.content.technology(id).is_some())
            .map(String::as_str)
    }

    pub fn research_path(&self, goal: &str, effects: &Effects) -> Result<Vec<String>, String> {
        let ordered = self
            .content
            .research_order([&goal.to_owned()], |id| effects.has(id))?;
        Ok(ordered.into())
    }

    pub fn research_cost(
        &self,
        id: &str,
        cities: usize,
        discoveries: &Discoveries,
    ) -> Option<Quantity> {
        let base = self.content.technology(id)?.cost.get();
        let holders = discoveries
            .values()
            .filter(|set| set.contains(id))
            .count()
            .min(7);
        let percent = 100 + 10 * cities.saturating_sub(1) - 4 * holders;
        Some(Quantity(i128::from(base) * percent as i128))
    }

    pub fn unlocks(&self, technology: &str) -> impl Iterator<Item = Unlocked<'_>> {
        self.content
            .entries
            .get(technology)
            .into_iter()
            .flat_map(|entry| &entry.effects)
            .filter_map(|effect| match &effect.kind {
                Kind::Unlock(id) => Some(
                    self.improvements()
                        .find(|improvement| improvement.id() == id)
                        .map_or(Unlocked::Building(id), Unlocked::Improvement),
                ),
                _ => None,
            })
    }

    pub fn improvements(&self) -> impl Iterator<Item = Improvement> {
        self.content.improvements.iter().copied()
    }

    pub(crate) fn check_improvement(&self, tile: &TileDefinition) -> Result<(), Refusal> {
        match tile.improvement {
            Some(unknown) if !self.content.improvements.contains(&unknown) => {
                Err(Refusal::NoSuchImprovement(unknown))
            }
            _ => Ok(()),
        }
    }

    pub fn improve(
        &self,
        tile: TileDefinition,
        improvement: Improvement,
        effects: &Effects,
    ) -> Result<(TileDefinition, u16), Refusal> {
        let (gains, rounds) = self.fitting(&tile, improvement)?;
        effects.require_unlock(&self.content, improvement.id())?;
        Ok((tile.with(improvement, gains)?, rounds))
    }

    pub(crate) fn improved(
        &self,
        tile: TileDefinition,
        improvement: Improvement,
    ) -> Result<TileDefinition, Refusal> {
        let (gains, _) = self.fitting(&tile, improvement)?;
        tile.with(improvement, gains)
    }

    fn fitting(
        &self,
        tile: &TileDefinition,
        improvement: Improvement,
    ) -> Result<(&[Effect], u16), Refusal> {
        if tile.improvement.is_some() {
            return Err(Refusal::AlreadyImproved(tile.at));
        }
        let Some(Entry {
            source: Source::Improvement { terrain, rounds },
            effects,
        }) = self.content.entries.get(improvement.id())
        else {
            return Err(Refusal::NoSuchImprovement(improvement));
        };
        if tile.terrain != *terrain {
            return Err(Refusal::WrongTerrain(tile.at));
        }
        Ok((effects, rounds.get()))
    }

    pub(crate) fn ledger(
        &self,
        effects: &Effects,
        city: CityId,
        round: u32,
        worked: &[TileDefinition],
    ) -> Ledger {
        let tiles = worked
            .iter()
            .map(|tile| (tile.yields, tile.improvement))
            .chain([(self.city_center, None)]);
        effects.ledger(&self.content, city, round, tiles)
    }

    pub fn convert(&self, ledger: Ledger, product: &str) -> Ledger {
        match self.content.entries.get(product) {
            Some(entry) if matches!(entry.source, Source::Process) => {
                ledger.converting(product, &entry.effects)
            }
            _ => ledger,
        }
    }

    pub fn forecast(
        &self,
        effects: &Effects,
        city: CityId,
        round: u32,
        population: u32,
        locked: &[Hex],
        land: impl IntoIterator<Item = TileDefinition>,
    ) -> Ledger {
        let worked = assign_citizens(land, locked, population);
        self.ledger(effects, city, round, &worked)
    }
}
