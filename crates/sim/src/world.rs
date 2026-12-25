use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::city::{City, CityId, CityReport, CityView, WORK_RADIUS};
use crate::definition::{InvalidDefinition, Rules, Settler, UnitId, WorldDefinition};
use crate::hex::Hex;
use crate::{Content, Effects, Ledger, Quantity};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Order {
    FoundCity { settler: UnitId },
    SetProduction { city: CityId, queue: Vec<String> },
    LockCitizen { city: CityId, tile: Hex },
    EndTurn,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    CityFounded {
        city: CityId,
        at: Hex,
    },
    ProductionSet {
        city: CityId,
        queue: Vec<String>,
    },
    CitizenLocked {
        city: CityId,
        tile: Hex,
    },
    TurnEnded {
        round: u32,
        unresolved: Vec<Unresolved>,
    },
    Settled(Settlement),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Unresolved {
    IdleSettler { settler: UnitId },
    EmptyQueue { city: CityId },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Settlement {
    pub round: u32,
    pub gold_added: Quantity,
    pub gold: Quantity,
    pub workers: u32,
    pub cities: Vec<CityReport>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    NoSuchSettler(UnitId),
    NoSuchCity(CityId),
    NoSuchBuilding(String),
    AlreadyBuilt(String),
    QueuedTwice(String),
    OffTheMap(Hex),
    CityCenter,
    TooFarToWork { tile: Hex, distance: u32 },
    AlreadyLocked(Hex),
}

impl fmt::Display for Refusal {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Refusal::NoSuchSettler(UnitId(id)) => write!(formatter, "there is no settler {id}"),
            Refusal::NoSuchCity(CityId(id)) => write!(formatter, "there is no city {id}"),
            Refusal::NoSuchBuilding(id) => write!(formatter, "there is no building {id:?}"),
            Refusal::AlreadyBuilt(id) => write!(formatter, "the city already has {id:?}"),
            Refusal::QueuedTwice(id) => write!(formatter, "{id:?} is queued twice"),
            Refusal::OffTheMap(tile) => write!(formatter, "{tile} is off the map"),
            Refusal::CityCenter => write!(formatter, "the city center is always worked"),
            Refusal::TooFarToWork { tile, distance } => write!(
                formatter,
                "{tile} is {distance} hexes from the city; citizens work within {WORK_RADIUS}"
            ),
            Refusal::AlreadyLocked(tile) => write!(formatter, "{tile} is already locked"),
        }
    }
}

impl std::error::Error for Refusal {}

#[derive(Clone, Debug)]
pub struct World {
    rules: Rules,
    round: u32,
    empire: Empire,
}

#[derive(Clone, Debug)]
struct Empire {
    gold: Quantity,
    effects: Effects,
    settler: Option<Settler>,
    cities: Vec<City>,
}

impl World {
    pub fn new(definition: WorldDefinition, content: Content) -> Result<Self, InvalidDefinition> {
        let (rules, settler, effects) = definition.validate(content)?;
        Ok(World {
            rules,
            round: 1,
            empire: Empire {
                gold: Quantity::ZERO,
                effects,
                settler: Some(settler),
                cities: Vec::new(),
            },
        })
    }

    pub fn apply(&mut self, order: &Order) -> Result<Vec<Event>, Refusal> {
        match order {
            Order::FoundCity { settler } => self.found_city(*settler),
            Order::SetProduction { city, queue } => self.set_production(*city, queue),
            Order::LockCitizen { city, tile } => self.lock_citizen(*city, *tile),
            Order::EndTurn => Ok(self.end_turn()),
        }
    }

    pub fn effects(&self) -> &Effects {
        &self.empire.effects
    }

    fn city(&self, id: CityId) -> Result<&City, Refusal> {
        self.empire
            .cities
            .iter()
            .find(|city| city.id == id)
            .ok_or(Refusal::NoSuchCity(id))
    }

    pub fn inspect_city(&self, id: CityId) -> Result<CityView, Refusal> {
        Ok(self
            .city(id)?
            .view(&self.rules, &self.empire.effects, self.round))
    }

    pub fn explain_city(&self, id: CityId) -> Result<Ledger, Refusal> {
        Ok(self
            .city(id)?
            .output(&self.rules, &self.empire.effects, self.round)
            .0)
    }

    pub fn preview_settlement(&self) -> Settlement {
        self.empire.clone().settle(&self.rules, self.round + 1)
    }

    pub fn unresolved_decisions(&self) -> Vec<Unresolved> {
        let idle_settler = self.empire.settler.map(|settler| Unresolved::IdleSettler {
            settler: settler.id,
        });
        let empty_queues = self
            .empire
            .cities
            .iter()
            .filter(|city| city.queue.is_empty())
            .map(|city| Unresolved::EmptyQueue { city: city.id });
        idle_settler.into_iter().chain(empty_queues).collect()
    }

    fn found_city(&mut self, id: UnitId) -> Result<Vec<Event>, Refusal> {
        let settler = self
            .empire
            .settler
            .take_if(|settler| settler.id == id)
            .ok_or(Refusal::NoSuchSettler(id))?;
        let city = CityId(self.empire.cities.len() as u32 + 1);
        self.empire.cities.push(City::new(city, settler.at));
        Ok(vec![Event::CityFounded {
            city,
            at: settler.at,
        }])
    }

    fn set_production(&mut self, id: CityId, queue: &[String]) -> Result<Vec<Event>, Refusal> {
        let city = city_mut(&mut self.empire.cities, id)?;
        let mut queued = BTreeSet::new();
        for building in queue {
            if self.rules.building_cost(building).is_none() {
                return Err(Refusal::NoSuchBuilding(building.clone()));
            }
            if self.empire.effects.buildings(id).contains(building) {
                return Err(Refusal::AlreadyBuilt(building.clone()));
            }
            if !queued.insert(building) {
                return Err(Refusal::QueuedTwice(building.clone()));
            }
        }
        city.queue = queue.to_vec();
        Ok(vec![Event::ProductionSet {
            city: id,
            queue: city.queue.clone(),
        }])
    }

    fn lock_citizen(&mut self, id: CityId, tile: Hex) -> Result<Vec<Event>, Refusal> {
        let city = city_mut(&mut self.empire.cities, id)?;
        let distance = tile.distance(city.at);
        if !self.rules.contains(tile) {
            return Err(Refusal::OffTheMap(tile));
        }
        if tile == city.at {
            return Err(Refusal::CityCenter);
        }
        if distance > u32::from(WORK_RADIUS) {
            return Err(Refusal::TooFarToWork { tile, distance });
        }
        if city.has_locked(tile) {
            return Err(Refusal::AlreadyLocked(tile));
        }
        city.lock(tile);
        Ok(vec![Event::CitizenLocked { city: id, tile }])
    }

    fn end_turn(&mut self) -> Vec<Event> {
        let ended = Event::TurnEnded {
            round: self.round,
            unresolved: self.unresolved_decisions(),
        };
        self.round += 1;
        let settlement = self.empire.settle(&self.rules, self.round);
        vec![ended, Event::Settled(settlement)]
    }
}

fn city_mut(cities: &mut [City], id: CityId) -> Result<&mut City, Refusal> {
    cities
        .iter_mut()
        .find(|city| city.id == id)
        .ok_or(Refusal::NoSuchCity(id))
}

impl Empire {
    fn settle(&mut self, rules: &Rules, round: u32) -> Settlement {
        let ledgers: Vec<_> = self
            .cities
            .iter()
            .map(|city| city.output(rules, &self.effects, round).0)
            .collect();
        let gold_added = ledgers
            .iter()
            .fold(Quantity::ZERO, |sum, ledger| sum + ledger.total.gold);
        self.gold = self.gold + gold_added;
        let cities = self
            .cities
            .iter_mut()
            .zip(ledgers)
            .map(|(city, ledger)| {
                let report = city.settle(ledger, rules);
                if let Some(id) = &report.completed {
                    self.effects
                        .acquire(&rules.content, id, Some(city.id), round)
                        .expect("only validated buildings enter the queue");
                }
                report
            })
            .collect();
        Settlement {
            round,
            gold_added,
            gold: self.gold,
            workers: self.effects.workers(),
            cities,
        }
    }
}
