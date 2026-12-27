use std::collections::BTreeSet;

use sim::{
    CityId, CityView, Effects, FOOD_PER_CITIZEN, Hex, Improvement, Ledger, Observation, Output,
    ProductKind, Quantity, Resource, ResourceKind, Rulebook, Situation, TileDefinition, UnitKind,
};

use crate::morale::Morale;
use crate::trace::Points;
use crate::treasury::Finances;

pub(crate) const HORIZON: Points = 40;
pub(crate) const FOOD: Points = 3;
pub(crate) const PRODUCTION: Points = 3;
pub(crate) const GOLD: Points = 1;
pub(crate) const SCIENCE: Points = 3;
const CULTURE: Points = 2;

const JOBS_PER_WORKER: usize = 3;

pub(crate) struct Outlook<'a> {
    pub(crate) observation: &'a Observation,
    pub(crate) book: &'a Rulebook,
    pub(crate) finances: Finances,
    pub(crate) gold: Points,
    pub(crate) morale: Option<Morale>,
}

pub(crate) struct Job {
    city: CityId,
    pub(crate) at: Hex,
    pub(crate) improvement: Improvement,
    pub(crate) rounds: u16,
    pub(crate) gain: Points,
}

pub(crate) struct NewCity {
    pub(crate) situation: Situation,
    pub(crate) output: Output,
    pub(crate) gain: Points,
}

pub(crate) fn price(cost: Quantity, weight: Points) -> Points {
    (cost.hundredths() * weight).max(1)
}

impl<'a> Outlook<'a> {
    pub(crate) fn new(observation: &'a Observation, book: &'a Rulebook) -> Self {
        let finances = Self::finances(observation, book);
        let mut outlook = Self {
            observation,
            book,
            gold: finances.weight_of_gold(),
            finances,
            morale: Self::morale(observation, book),
        };
        outlook.take_stock();
        outlook
    }

    pub(crate) fn worth(&self, output: Output) -> Points {
        output.food.hundredths() * FOOD
            + output.production.hundredths() * PRODUCTION
            + output.gold.hundredths() * self.gold
            + output.science.hundredths() * SCIENCE
            + output.culture.hundredths() * CULTURE
    }

    pub(crate) fn effects(&self) -> &'a Effects {
        &self.observation.effects
    }

    pub(crate) fn tile(&self, at: Hex) -> Option<TileDefinition> {
        self.observation.map.tiles.get(&at).map(|seen| seen.tile)
    }

    pub(crate) fn land(&self, city: &CityView) -> Vec<TileDefinition> {
        city.territory
            .iter()
            .filter(|&&at| at != city.at)
            .filter_map(|&at| self.tile(at))
            .collect()
    }

    pub(crate) fn forecast(
        &self,
        city: &CityView,
        population: u32,
        effects: &Effects,
        land: &[TileDefinition],
    ) -> Ledger {
        self.book.forecast(
            effects,
            Situation {
                population,
                ..city.situation(self.observation.next_settlement())
            },
            &city.locked_tiles,
            land.iter().copied(),
        )
    }

    pub(crate) fn next_size(
        &self,
        city: &CityView,
        effects: &Effects,
        land: &[TileDefinition],
    ) -> Output {
        self.forecast(city, city.population + 1, effects, land)
            .total
    }

    pub(crate) fn building_gain(&self, city: &CityView, effects: &Effects, id: &str) -> Points {
        let content = self.book.content();
        let round = self.observation.round;
        let Some((with, workers)) = effects.with_building(content, id, city.city, round) else {
            return 0;
        };
        let land = self.land(city);
        let before = self.next_size(city, effects, &land);
        let after = self.next_size(city, &with, &land);
        let gain = self.worth(after) - self.worth(before)
            + self.mood_gain(
                self.next_mood(city, effects, before),
                self.next_mood(city, &with, after),
            );
        if workers == 0 {
            gain
        } else {
            gain + Points::from(workers) * self.worker_gain(effects)
        }
    }

    pub(crate) fn worker_gain(&self, effects: &Effects) -> Points {
        self.gain_from_workers_on(&self.jobs(effects), 1)
    }

    pub(crate) fn gain_from_workers_on(&self, jobs: &[Job], more: usize) -> Points {
        let workers = self.living(UnitKind::Worker) + self.expected(UnitKind::Worker);
        let mut hexes = BTreeSet::new();
        let distinct = jobs.iter().filter(|job| hexes.insert(job.at));
        let theirs = distinct
            .skip(workers * JOBS_PER_WORKER)
            .take(more * JOBS_PER_WORKER);
        theirs.map(|job| job.gain).sum::<Points>() - self.upkeep_of_units(more) * self.gold
    }

    pub(crate) fn living(&self, kind: UnitKind) -> usize {
        let units = self.observation.map.units.iter();
        units.filter(|unit| unit.kind == kind).count()
    }

    pub(crate) fn expected(&self, kind: UnitKind) -> usize {
        let seen = self.observation;
        let pending = seen
            .pending
            .iter()
            .filter(|delivery| delivery.kind == kind)
            .map(|delivery| delivery.count as usize);
        let training = seen
            .cities
            .iter()
            .filter_map(|city| self.book.product(city.queue.first()?))
            .filter(|product| product.kind == ProductKind::Unit(kind));
        pending.sum::<usize>() + training.count()
    }

    fn luxury_on(&self, tile: &TileDefinition) -> Option<Resource> {
        let is_luxury = |&it: &Resource| self.book.resource_kind(it) == Some(ResourceKind::Luxury);
        tile.resource.filter(is_luxury)
    }

    pub(crate) fn luxuries(
        &self,
        land: impl IntoIterator<Item = TileDefinition>,
    ) -> BTreeSet<Resource> {
        let land = land.into_iter();
        land.filter_map(|tile| self.luxury_on(&tile)).collect()
    }

    pub(crate) fn owned_luxuries(&self) -> BTreeSet<Resource> {
        let cities = self.observation.cities.iter();
        let land = cities.flat_map(|city| &city.territory);
        self.luxuries(land.filter_map(|&at| self.tile(at)))
    }

    fn connected_luxuries(&self, effects: &Effects) -> BTreeSet<Resource> {
        let seen = self.observation;
        let connects = |tile: &TileDefinition, by| self.book.connects(by, tile);
        let is_connected = |city: &CityView, tile: &TileDefinition| {
            let underway = seen.projects.iter().filter(|project| project.at == tile.at);
            if tile.at == city.at {
                let luxury = tile.resource;
                luxury.is_some_and(|it| self.book.missing_technology(it, effects).is_none())
            } else {
                let mut works = tile
                    .improvement
                    .into_iter()
                    .chain(underway.map(|it| it.improvement));
                works.any(|by| connects(tile, by))
            }
        };
        let land = seen.cities.iter().flat_map(|city| {
            let tiles = city.territory.iter().filter_map(|&at| self.tile(at));
            tiles.filter(move |tile| is_connected(city, tile))
        });
        self.luxuries(land)
    }

    fn prize_new_luxuries(&self, jobs: &mut [Job], effects: &Effects) {
        let mut connected = self.connected_luxuries(effects);
        jobs.sort_by_key(|job| (-job.gain, job.at));
        for job in jobs {
            let tile = self.tile(job.at).expect("a job is on known land");
            if self.book.connects(job.improvement, &tile)
                && let Some(luxury) = self.luxury_on(&tile)
                && connected.insert(luxury)
            {
                let mut cities = self.observation.cities.iter();
                let home = cities.find(|city| city.city == job.city);
                job.gain += home.map_or(0, |home| {
                    self.gain_from_a_luxury_in(home) + self.gain_from_supplying(luxury, home)
                });
            }
        }
    }

    pub(crate) fn jobs(&self, effects: &Effects) -> Vec<Job> {
        let busy: BTreeSet<_> = self
            .observation
            .projects
            .iter()
            .map(|project| project.at)
            .collect();
        let mut jobs = Vec::new();
        for city in &self.observation.cities {
            let mut land = self.land(city);
            let before = self.next_size(city, effects, &land);
            let mood = self.next_mood(city, effects, before);
            let before = self.worth(before);
            for index in 0..land.len() {
                let tile = land[index];
                if busy.contains(&tile.at) {
                    continue;
                }
                for improvement in self.book.improvements() {
                    let Ok((improved, rounds)) = self.book.improve(tile, improvement, effects)
                    else {
                        continue;
                    };
                    land[index] = improved;
                    let after = self.next_size(city, effects, &land);
                    land[index] = tile;
                    let gain = self.worth(after) - before
                        + self.mood_gain(mood, self.next_mood(city, effects, after));
                    jobs.push(Job {
                        city: city.city,
                        at: tile.at,
                        improvement,
                        rounds,
                        gain,
                    });
                }
            }
        }
        self.prize_new_luxuries(&mut jobs, effects);
        jobs.retain(|job| job.gain > 0);
        jobs.sort_by_key(|job| (-job.gain, job.at));
        jobs
    }

    pub(crate) fn new_city(
        &self,
        population: u32,
        land: impl IntoIterator<Item = TileDefinition>,
    ) -> NewCity {
        let situation = Situation {
            city: CityId(self.observation.cities.len() as u32 + 1),
            round: self.observation.next_settlement(),
            population,
            connected: false,
            celebrating: false,
        };
        let ledger = self.book.forecast(self.effects(), situation, &[], land);
        let eaten = Points::from(population) * Points::from(FOOD_PER_CITIZEN) * 100;
        NewCity {
            situation,
            output: ledger.total,
            gain: self.worth(ledger.total) - eaten * FOOD,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use sim::{Content, World};

    use super::*;

    #[test]
    fn a_forecast_at_todays_size_is_the_citys_own_ledger_connected_or_not() {
        let scenario = include_str!("../../../scenarios/closed-pass.json");
        let rules = include_str!("../../../scenarios/rules/first-cities.json");
        let mut setup = serde_json::from_str::<Value>(scenario).unwrap()["world"].take();
        for (rights, gold) in [(setup["passage_rights"].clone(), 4), (json!([]), 0)] {
            setup["passage_rights"] = rights;
            let definition = serde_json::from_value(setup.clone()).unwrap();
            let world = World::new(&definition, Content::load(rules).unwrap()).unwrap();
            let observation = world.observe();
            let outlook = Outlook::new(&observation, world.rulebook());
            let city = &observation.cities[1];
            let land = outlook.land(city);
            let forecast = outlook.forecast(city, city.population, outlook.effects(), &land);
            assert_eq!(forecast.total, city.output);
            assert_eq!(forecast.total.gold.hundredths(), gold * 100);
        }
    }
}
