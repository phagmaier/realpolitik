use std::collections::BTreeMap;
use std::num::NonZeroU32;

use serde::Serialize;

use crate::city::assign_citizens;
use crate::content::{Effect, Kind, Source, Yield};
use crate::research::Discoveries;
use crate::{
    Amount, CityId, CityView, Content, Effects, Hex, Improvement, Ledger, Quantity, Refusal,
    Resource, ResourceKind, RoadCondition, Situation, Stocks, TileDefinition, UnitKind, Yields,
};

const CITIZENS_FOR_A_SETTLER: u32 = 4;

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
    pub needs: Option<Resource>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unlocked<'a> {
    Building(&'a str),
    Improvement(Improvement),
}

fn spare(resources: &Stocks, need: Resource) -> u32 {
    resources.get(&need).map_or(0, |stock| stock.spare)
}

impl Yields {
    fn changed_by<'a>(
        mut self,
        gains: impl IntoIterator<Item = &'a Effect>,
        change: impl Fn(u32, u32) -> Option<u32>,
    ) -> Option<Self> {
        for gain in gains {
            let (Kind::Yield(kind), Amount::Flat(n)) = (&gain.kind, gain.amount) else {
                unreachable!("validated improvements, resources and natural wonders")
            };
            let value = match kind {
                Yield::Food => &mut self.food,
                Yield::Production => &mut self.production,
                Yield::Gold => &mut self.gold,
                Yield::Science => &mut self.science,
                Yield::Culture => &mut self.culture,
            };
            *value = change(*value, n.into())?;
        }
        Some(self)
    }

    pub(crate) fn with<'a>(self, gains: impl IntoIterator<Item = &'a Effect>) -> Option<Self> {
        self.changed_by(gains, u32::checked_add)
    }

    fn without<'a>(self, gains: impl IntoIterator<Item = &'a Effect>) -> Self {
        let left = self.changed_by(gains, |value, gain| Some(value.saturating_sub(gain)));
        left.expect("a saturating change")
    }
}

impl TileDefinition {
    pub fn has_road(&self) -> bool {
        self.road == Some(RoadCondition::Complete)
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

    pub fn city_state_name(&self, id: &str) -> Option<&str> {
        let city_state = self.content.city_state(id)?;
        Some(&city_state.name)
    }

    pub fn is_city_state(&self, effects: &Effects) -> bool {
        effects.city_state(&self.content).is_some()
    }

    pub fn product(&self, id: &str) -> Option<Product<'_>> {
        let (id, entry) = self.content.entries.get_key_value(id)?;
        let (kind, cost, needs) = match &entry.source {
            Source::Building { cost, .. } => (
                ProductKind::Building,
                Some(self.building_costs.get(id).unwrap_or(cost)),
                None,
            ),
            Source::Training { unit, cost, needs } => {
                (ProductKind::Unit(*unit), Some(cost), *needs)
            }
            Source::Process => (ProductKind::Process, None, None),
            _ => return None,
        };
        Some(Product {
            id,
            kind,
            cost: cost.map(|cost| Quantity::whole(i64::from(cost.get()))),
            needs,
        })
    }

    fn is_too_small(population: u32, kind: ProductKind) -> bool {
        kind == ProductKind::Unit(UnitKind::Settler) && population < CITIZENS_FOR_A_SETTLER
    }

    pub(crate) fn stops_work(
        product: &Product,
        population: u32,
        resources: &Stocks,
    ) -> Option<Refusal> {
        if Self::is_too_small(population, product.kind) {
            return Some(Refusal::TooSmall);
        }
        let short = |need: &Resource| resources.get(need).is_some_and(|stock| stock.short > 0);
        product.needs.filter(short).map(Refusal::NoResource)
    }

    pub fn obstacle(&self, city: &CityView, id: &str) -> Option<Refusal> {
        let product = self.product(id)?;
        let is_reserved = city.queue.iter().any(|queued| queued == id);
        let has_none = |need: &Resource| !is_reserved && spare(&city.resources, *need) == 0;
        Self::stops_work(&product, city.population, &city.resources)
            .or(product.needs.filter(has_none).map(Refusal::NoResource))
    }

    pub(crate) fn check_queue(
        &self,
        queue: &[String],
        city: CityId,
        population: u32,
        already_queued: &[String],
        effects: &Effects,
        resources: &Stocks,
    ) -> Result<(), Refusal> {
        let copies = |queue: &[String], item| queue.iter().filter(|&other| other == item).count();
        let users = |queue: &[String], need| {
            let products = queue.iter().filter_map(|id| self.product(id));
            products
                .filter(|product| product.needs == Some(need))
                .count()
        };
        for (index, item) in queue.iter().enumerate() {
            let product = self
                .product(item)
                .ok_or_else(|| Refusal::NoSuchBuilding(item.clone()))?;
            if product.kind == ProductKind::Unit(UnitKind::Settler) && self.is_city_state(effects) {
                return Err(Refusal::OneCity);
            }
            let added = copies(&queue[..=index], item) > copies(already_queued, item);
            if added && Self::is_too_small(population, product.kind) {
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
            if let Some(need) = product.needs {
                let allowed = users(already_queued, need) + spare(resources, need) as usize;
                if users(&queue[..=index], need) > allowed {
                    return Err(Refusal::NoResource(need));
                }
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
                .check_queue(
                    queue,
                    city.city,
                    city.population,
                    &[],
                    effects,
                    &city.resources,
                )
                .err();
            Some((product, refusal))
        })
    }

    pub fn turns_to_finish(&self, city: &CityView, id: &str) -> Option<i128> {
        if self.obstacle(city, id).is_some() {
            return None;
        }
        let paid = city.progress.get(id).copied().unwrap_or_default() + city.production_overflow;
        let product = self.product(id)?;
        let each_turn = city
            .discontent
            .on_work(city.output.production, product.kind);
        paid.settlements_to(self.cost_in(city, id)?, each_turn)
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

    pub fn resources(&self) -> impl Iterator<Item = Resource> {
        self.content.resources.keys().copied()
    }

    pub fn needed_by(&self, unit: UnitKind) -> Option<Resource> {
        self.content.needed_by(unit)
    }

    pub fn connected_by(&self, resource: Resource) -> Option<Improvement> {
        let deposit = self.content.resources.get(&resource)?;
        Some(deposit.improvement)
    }

    pub fn resource_kind(&self, resource: Resource) -> Option<ResourceKind> {
        let deposit = self.content.resources.get(&resource)?;
        Some(deposit.kind)
    }

    pub(crate) fn check_resource(&self, tile: &TileDefinition) -> Result<(), String> {
        let Some(resource) = tile.resource else {
            return Ok(());
        };
        let Some(improvement) = self.connected_by(resource) else {
            return Err(format!("there is no resource {:?}", resource.id()));
        };
        self.fitting(&self.cleared(*tile), improvement)
            .map(|_| ())
            .map_err(|refusal| {
                format!(
                    "{:?} cannot connect {:?}: {refusal}",
                    improvement.id(),
                    resource.id()
                )
            })
    }

    pub(crate) fn check_improvement(&self, tile: &TileDefinition) -> Result<(), Refusal> {
        match tile.improvement {
            Some(unknown) if !self.content.changes_yields(unknown) => {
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
        let (_, rounds) = self.fitting(&tile, improvement)?;
        effects.require_unlock(&self.content, improvement.id())?;
        Ok((self.improved(tile, improvement)?, rounds))
    }

    pub fn is_road(&self, improvement: Improvement) -> bool {
        self.content.is_road(improvement)
    }

    pub fn road(&self) -> Option<Improvement> {
        self.improvements().find(|&it| self.is_road(it))
    }

    pub(crate) fn improved(
        &self,
        tile: TileDefinition,
        improvement: Improvement,
    ) -> Result<TileDefinition, Refusal> {
        let (gains, _) = self.fitting(&tile, improvement)?;
        if self.is_road(improvement) {
            return Ok(TileDefinition {
                road: Some(RoadCondition::Complete),
                ..tile
            });
        }
        let cleared = self.cleared(tile);
        let yields = cleared.yields.with(gains);
        Ok(TileDefinition {
            improvement: Some(improvement),
            yields: yields.ok_or(Refusal::YieldLimit(tile.at))?,
            ..cleared
        })
    }

    pub(crate) fn cleared(&self, tile: TileDefinition) -> TileDefinition {
        let gains = tile.improvement.map(|built| self.gains(&tile, built));
        TileDefinition {
            improvement: None,
            yields: tile.yields.without(gains.into_iter().flatten()),
            ..tile
        }
    }

    pub fn with_deposit(&self, tile: TileDefinition) -> TileDefinition {
        let waiting = tile
            .resource
            .filter(|&resource| self.connected_by(resource) != tile.improvement);
        let gains = waiting.map_or(&[][..], |resource| self.effects(resource.id()));
        TileDefinition {
            yields: tile.yields.with(gains).unwrap_or(tile.yields),
            ..tile
        }
    }

    pub fn only_on_deposit(&self, improvement: Improvement) -> bool {
        let entry = self.content.entries.get(improvement.id());
        let source = entry.map(|entry| &entry.source);
        matches!(
            source,
            Some(Source::Improvement {
                only_on_deposit: true,
                ..
            })
        )
    }

    pub fn has_ruins(&self) -> bool {
        self.content.has_ruins()
    }

    pub fn has_natural_wonders(&self) -> bool {
        self.content.landmarks().next().is_some()
    }

    pub fn connects(&self, improvement: Improvement, tile: &TileDefinition) -> bool {
        let connected_by = tile
            .resource
            .and_then(|resource| self.connected_by(resource));
        connected_by == Some(improvement)
    }

    fn gains(
        &self,
        tile: &TileDefinition,
        improvement: Improvement,
    ) -> impl Iterator<Item = &Effect> {
        let resource = tile.resource.filter(|_| self.connects(improvement, tile));
        let extra = resource.map_or(&[][..], |resource| self.effects(resource.id()));
        self.effects(improvement.id()).iter().chain(extra)
    }

    fn fitting(
        &self,
        tile: &TileDefinition,
        improvement: Improvement,
    ) -> Result<(impl Iterator<Item = &Effect>, u16), Refusal> {
        let entry = self.content.entries.get(improvement.id());
        let entry = entry.ok_or(Refusal::NoSuchImprovement(improvement))?;
        let connects = self.connects(improvement, tile);
        let (is_done, terrain, needs_deposit, rounds) = match &entry.source {
            Source::Improvement {
                terrain,
                rounds,
                only_on_deposit,
            } => {
                let stays = |built| built == improvement || !connects;
                let is_done = tile.improvement.is_some_and(stays);
                (is_done, *terrain, *only_on_deposit, rounds)
            }
            Source::Road { rounds } => (tile.has_road(), tile.terrain, false, rounds),
            _ => return Err(Refusal::NoSuchImprovement(improvement)),
        };
        if is_done {
            return Err(Refusal::AlreadyImproved(tile.at));
        }
        if tile.terrain != terrain || terrain.land_cost().is_none() {
            return Err(Refusal::WrongTerrain(tile.at));
        }
        if needs_deposit && !connects {
            return Err(Refusal::NoDeposit(tile.at));
        }
        Ok((self.gains(tile, improvement), rounds.get()))
    }

    pub(crate) fn ledger(
        &self,
        effects: &Effects,
        situation: Situation,
        worked: &[TileDefinition],
    ) -> Ledger {
        let tiles = worked
            .iter()
            .map(|tile| (tile.yields, tile.improvement))
            .chain([(self.city_center, None)]);
        effects.ledger(&self.content, situation, tiles)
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
        situation: Situation,
        locked: &[Hex],
        land: impl IntoIterator<Item = TileDefinition>,
    ) -> Ledger {
        let worked = assign_citizens(land, locked, situation.population);
        self.ledger(effects, situation, &worked)
    }
}
