use std::collections::BTreeMap;

use crate::city::{claim_cost, first_land, purchase_cost};
use crate::passage::connections;
use crate::{
    ActorId, CITY_SPACING, CityId, CityView, Connection, Hex, Observation, Output, Quantity,
    Rulebook, Stocks,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Barred {
    Unexplored,
    Impassable,
    TooCloseTo(Hex),
    ForeignLand(ActorId),
}

impl Observation {
    pub fn known_centers(&self) -> impl Iterator<Item = Hex> + Clone {
        let own = self.cities.iter().map(|city| city.at);
        let foreign = self.map.tiles.iter();
        let foreign = foreign.filter(|(_, seen)| seen.foreign_city.is_some());
        own.chain(foreign.map(|(&at, _)| at))
    }

    pub fn bars_founding(&self, at: Hex) -> Option<Barred> {
        let Some(seen) = self.map.tiles.get(&at) else {
            return Some(Barred::Unexplored);
        };
        let nearest = self
            .known_centers()
            .min_by_key(|city| (city.distance(at), *city));
        if seen.tile.terrain.land_cost().is_none() {
            Some(Barred::Impassable)
        } else if let Some(city) = nearest.filter(|city| city.distance(at) < CITY_SPACING) {
            Some(Barred::TooCloseTo(city))
        } else {
            seen.foreign_owner.map(Barred::ForeignLand)
        }
    }

    pub fn preview_founding(
        &self,
        book: &Rulebook,
        at: Hex,
        new_roads: &[Hex],
    ) -> Result<CityView, Barred> {
        if let Some(barred) = self.bars_founding(at) {
            return Err(barred);
        }
        let owned = self.cities.iter().map(|city| &city.territory);
        let mut city = CityView {
            city: CityId(self.cities.len() as u32 + 1),
            name: String::new(),
            at,
            population: 1,
            connection: Connection::Isolated {
                unhappy: 0,
                blocked_by: Vec::new(),
            },
            resources: Stocks::new(),
            output: Output::default(),
            sources: Vec::new(),
            food_surplus: Quantity::ZERO,
            food_stored: Quantity::ZERO,
            food_to_grow: Quantity::ZERO,
            worked_tiles: Vec::new(),
            locked_tiles: Vec::new(),
            queue: Vec::new(),
            progress: BTreeMap::new(),
            invested: BTreeMap::new(),
            production_overflow: Quantity::ZERO,
            buildings: Default::default(),
            closed: Default::default(),
            territory: first_land(at, &self.map, owned),
            culture_stored: Quantity::ZERO,
            claim_cost: claim_cost(0),
            purchase_cost: purchase_cost(0),
        };
        let links = self.links_with(new_roads, Some(&city));
        let is_certain = |known: &_| self.map.is_certain(known);
        let cities = self.cities.iter().chain([&city]);
        let places = cities.clone().map(|city| (city.at, city.population));
        let mut connections = connections(&links, is_certain, places);
        let resources = self.stocks(book, cities, &connections).pop();
        city.resources = resources.unwrap_or_default();
        city.connection = connections.pop().unwrap_or(city.connection);
        Ok(self.recounted(book, &self.effects, city))
    }

    pub fn preview_grown(&self, book: &Rulebook, city: &CityView, population: u32) -> CityView {
        let mut city = CityView {
            population,
            ..city.clone()
        };
        loop {
            let land = self.claimable(&city);
            let land: Vec<_> = land.filter(|at| !city.territory.contains(at)).collect();
            if land.is_empty() {
                return self.recounted(book, &self.effects, city);
            }
            city.territory.extend(land);
        }
    }
}
