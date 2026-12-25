use std::collections::{BTreeSet, VecDeque};
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::city::{City, CityId, CityReport, CityView, WORK_RADIUS};
use crate::civilian::Civilians;
use crate::content::Source;
use crate::definition::{InvalidDefinition, Rules, UnitId, WorldDefinition};
use crate::exploration::{Exploration, MapView, Observation, UnitKind};
use crate::hex::Hex;
use crate::research::Research;
use crate::{
    Content, Effects, Improvement, Ledger, Project, Quantity, ResearchReport, TileDefinition, Unit,
};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Order {
    Move {
        unit: UnitId,
        path: Vec<Hex>,
    },
    FoundCity {
        settler: UnitId,
    },
    SetProduction {
        city: CityId,
        queue: Vec<String>,
    },
    LockCitizen {
        city: CityId,
        tile: Hex,
    },
    BuyTile {
        city: CityId,
        tile: Hex,
    },
    Improve {
        worker: UnitId,
        improvement: Improvement,
    },
    SetResearch {
        queue: Vec<String>,
    },
    EndTurn,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    Moved {
        unit: UnitId,
        at: Hex,
        spent: u8,
        remaining: u8,
        stopped_before: Option<Hex>,
    },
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
    TileBought {
        city: CityId,
        tile: Hex,
        cost: Quantity,
    },
    ImprovementStarted(Project),
    ResearchSet {
        queue: VecDeque<String>,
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
    IdleUnit { unit: UnitId },
    IdleSettler { settler: UnitId },
    EmptyQueue { city: CityId },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Settlement {
    pub round: u32,
    pub gold_added: Quantity,
    pub gold: Quantity,
    pub workers: u32,
    pub research: ResearchReport,
    pub spawned: Vec<Unit>,
    pub improved: Vec<TileDefinition>,
    pub cities: Vec<CityReport>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    NoSuchUnit(UnitId),
    EmptyPath,
    NotAdjacent { from: Hex, to: Hex },
    Impassable(Hex),
    Occupied(Hex),
    InsufficientMovement(Hex),
    NoSuchSettler(UnitId),
    NoSuchCity(CityId),
    NoSuchBuilding(String),
    AlreadyBuilt(String),
    QueuedTwice(String),
    OffTheMap(Hex),
    CityCenter,
    TooFarToWork { tile: Hex, distance: u32 },
    AlreadyLocked(Hex),
    TooClose,
    TooSmall,
    NotWorkable(Hex),
    NotOnBorder(Hex),
    InsufficientGold,
    Locked(String),
    InvalidResearch(String),
    NotWorker(UnitId),
    AlreadyImproved(Hex),
    UnavailableImprovement,
    WrongTerrain(Hex),
    YieldLimit(Hex),
}

impl fmt::Display for Refusal {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Refusal::NoSuchUnit(UnitId(id)) => write!(formatter, "you have no unit {id}"),
            Refusal::EmptyPath => write!(formatter, "a move needs at least one step"),
            Refusal::NotAdjacent { from, to } => {
                write!(formatter, "{to} is not adjacent to {from}")
            }
            Refusal::Impassable(tile) => write!(formatter, "{tile} is impassable"),
            Refusal::Occupied(tile) => write!(formatter, "{tile} is occupied"),
            Refusal::InsufficientMovement(tile) => {
                write!(formatter, "not enough movement to enter {tile}")
            }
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
            Refusal::TooClose => write!(formatter, "cities must be at least four hexes apart"),
            Refusal::TooSmall => write!(formatter, "training a settler requires four citizens"),
            Refusal::NotWorkable(at) => write!(
                formatter,
                "{at} must be an owned tile outside the city center"
            ),
            Refusal::NotOnBorder(at) => write!(
                formatter,
                "{at} must be unowned and on the city's border within three hexes"
            ),
            Refusal::InsufficientGold => write!(formatter, "not enough gold to buy this tile"),
            Refusal::Locked(id) => write!(formatter, "research {id:?} first"),
            Refusal::InvalidResearch(problem) => formatter.write_str(problem),
            Refusal::NotWorker(UnitId(id)) => write!(formatter, "unit {id} is not a worker"),
            Refusal::AlreadyImproved(at) => write!(formatter, "{at} is already improved"),
            Refusal::UnavailableImprovement => write!(formatter, "that improvement is unavailable"),
            Refusal::WrongTerrain(at) => write!(formatter, "unsuitable terrain at {at}"),
            Refusal::YieldLimit(at) => write!(formatter, "improvement exceeds yield limit at {at}"),
        }
    }
}

impl std::error::Error for Refusal {}

#[derive(Clone, Debug)]
pub struct World {
    rules: Rules,
    round: u32,
    empire: Empire,
    exploration: Exploration,
}

#[derive(Clone, Debug)]
struct Empire {
    gold: Quantity,
    effects: Effects,
    cities: Vec<City>,
    research: Research,
    civilians: Civilians,
}

impl World {
    pub fn new(definition: WorldDefinition, content: Content) -> Result<Self, InvalidDefinition> {
        let start = definition.settler.at;
        let (rules, mut exploration, effects) = definition.validate(content)?;
        let mut civilians = Civilians::new(&exploration.view);
        if effects.workers_granted() > 0 {
            civilians.enqueue(start, UnitKind::Worker, effects.workers_granted());
            let spawned = civilians.deliver(&exploration.view);
            exploration.view.units.extend(spawned);
            exploration.reveal(&rules, &[], 1);
        }
        Ok(World {
            rules,
            round: 1,
            empire: Empire {
                gold: Quantity::ZERO,
                effects,
                cities: Vec::new(),
                research: Research::default(),
                civilians,
            },
            exploration,
        })
    }

    pub fn apply(&mut self, order: &Order) -> Result<Vec<Event>, Refusal> {
        match order {
            Order::Move { unit, path } => {
                let moved = self.exploration.move_unit(
                    *unit,
                    path,
                    &self.rules,
                    &self.empire.cities,
                    self.round,
                )?;
                Ok(vec![moved])
            }
            Order::FoundCity { settler } => self.found_city(*settler),
            Order::SetProduction { city, queue } => self.set_production(*city, queue),
            Order::LockCitizen { city, tile } => self.lock_citizen(*city, *tile),
            Order::BuyTile { city, tile } => self.buy_tile(*city, *tile),
            Order::Improve {
                worker,
                improvement,
            } => {
                let unit = self
                    .exploration
                    .view
                    .units
                    .iter_mut()
                    .find(|u| u.id == *worker)
                    .ok_or(Refusal::NoSuchUnit(*worker))?;
                let project = self.empire.civilians.start(
                    unit,
                    *improvement,
                    &self.rules,
                    &self.empire.cities,
                    &self.empire.effects,
                )?;
                Ok(vec![Event::ImprovementStarted(project)])
            }
            Order::SetResearch { queue } => {
                let ordered = self
                    .rules
                    .content
                    .research_order(queue, |id| self.empire.effects.has(id))
                    .map_err(Refusal::InvalidResearch)?;
                self.empire.research.queue = ordered.clone();
                Ok(vec![Event::ResearchSet { queue: ordered }])
            }
            Order::EndTurn => Ok(self.end_turn()),
        }
    }

    pub fn map(&self) -> &MapView {
        &self.exploration.view
    }

    pub fn observe(&self) -> Observation {
        let cities: Vec<_> = self
            .empire
            .cities
            .iter()
            .map(|city| city.view(&self.rules, &self.empire.effects, self.round))
            .collect();
        let science = cities
            .iter()
            .fold(Quantity::ZERO, |sum, city| sum + city.output.science);
        Observation {
            round: self.round,
            gold: self.empire.gold,
            workers: self.map().workers(),
            research: self.empire.research.view(
                &self.rules,
                cities.len(),
                &self.empire.effects,
                science,
            ),
            projects: self.empire.civilians.projects.values().copied().collect(),
            pending: self.empire.civilians.pending.clone(),
            cities,
            map: self.map().clone(),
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
        self.empire
            .clone()
            .settle(&self.rules, self.map(), self.round + 1)
    }

    pub fn unresolved_decisions(&self) -> Vec<Unresolved> {
        let idle_units = self
            .map()
            .units
            .iter()
            .filter(|unit| unit.movement > 0)
            .map(|unit| match unit.kind {
                UnitKind::Settler => Unresolved::IdleSettler { settler: unit.id },
                _ => Unresolved::IdleUnit { unit: unit.id },
            });
        let empty_queues = self
            .empire
            .cities
            .iter()
            .filter(|city| city.queue.is_empty())
            .map(|city| Unresolved::EmptyQueue { city: city.id });
        idle_units.chain(empty_queues).collect()
    }

    fn found_city(&mut self, id: UnitId) -> Result<Vec<Event>, Refusal> {
        let units = &mut self.exploration.view.units;
        let index = units
            .iter()
            .position(|unit| unit.id == id && unit.kind == UnitKind::Settler)
            .ok_or(Refusal::NoSuchSettler(id))?;
        let at = units[index].at;
        if self
            .empire
            .cities
            .iter()
            .any(|city| city.at.distance(at) < 4)
        {
            return Err(Refusal::TooClose);
        }
        units.remove(index);
        let city = CityId(self.empire.cities.len() as u32 + 1);
        self.empire
            .cities
            .push(City::new(city, at, &self.rules, &self.empire.cities));
        self.exploration
            .reveal(&self.rules, &self.empire.cities, self.round);
        Ok(vec![Event::CityFounded { city, at }])
    }

    fn set_production(&mut self, id: CityId, queue: &[String]) -> Result<Vec<Event>, Refusal> {
        let city = city_mut(&mut self.empire.cities, id)?;
        let mut queued = BTreeSet::new();
        for item in queue {
            if self.rules.production_cost(item).is_none() {
                return Err(Refusal::NoSuchBuilding(item.clone()));
            }
            let source = &self.rules.content.entries[item].source;
            if !city.can_train(source) {
                return Err(Refusal::TooSmall);
            }
            self.empire
                .effects
                .require_unlock(&self.rules.content, item)?;
            if self.empire.effects.buildings(id).contains(item) {
                return Err(Refusal::AlreadyBuilt(item.clone()));
            }
            if matches!(source, Source::Building { .. }) && !queued.insert(item) {
                return Err(Refusal::QueuedTwice(item.clone()));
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
        if !self.rules.size.contains(tile) {
            return Err(Refusal::OffTheMap(tile));
        }
        if tile == city.at {
            return Err(Refusal::CityCenter);
        }
        if distance > u32::from(WORK_RADIUS) {
            return Err(Refusal::TooFarToWork { tile, distance });
        }
        if !city.territory.contains(&tile) {
            return Err(Refusal::NotWorkable(tile));
        }
        if city.has_locked(tile) {
            return Err(Refusal::AlreadyLocked(tile));
        }
        city.lock(tile);
        Ok(vec![Event::CitizenLocked { city: id, tile }])
    }

    fn buy_tile(&mut self, id: CityId, tile: Hex) -> Result<Vec<Event>, Refusal> {
        let city = self.city(id)?;
        if !city.can_claim(tile, &self.rules, &self.empire.cities) {
            return Err(Refusal::NotOnBorder(tile));
        }
        let cost = city.purchase_cost();
        if self.empire.gold < cost {
            return Err(Refusal::InsufficientGold);
        }
        city_mut(&mut self.empire.cities, id)?.claim(tile);
        self.empire.gold = self.empire.gold - cost;
        Ok(vec![Event::TileBought {
            city: id,
            tile,
            cost,
        }])
    }

    fn end_turn(&mut self) -> Vec<Event> {
        let ended = Event::TurnEnded {
            round: self.round,
            unresolved: self.unresolved_decisions(),
        };
        self.round += 1;
        let settlement = self
            .empire
            .settle(&self.rules, &self.exploration.view, self.round);
        for &tile in &settlement.improved {
            self.rules.update_tile(tile);
        }
        if !settlement.spawned.is_empty() || !settlement.improved.is_empty() {
            self.exploration
                .view
                .units
                .extend_from_slice(&settlement.spawned);
            self.exploration
                .reveal(&self.rules, &self.empire.cities, self.round);
        }
        self.exploration
            .refresh(self.round, &self.empire.civilians.projects);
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
    fn settle(&mut self, rules: &Rules, view: &MapView, round: u32) -> Settlement {
        let ledgers: Vec<_> = self
            .cities
            .iter()
            .map(|city| city.output(rules, &self.effects, round).0)
            .collect();
        let gold_added = ledgers
            .iter()
            .fold(Quantity::ZERO, |sum, ledger| sum + ledger.total.gold);
        self.gold = self.gold + gold_added;
        let mut science = Quantity::ZERO;
        let mut cities = Vec::with_capacity(self.cities.len());
        for (index, ledger) in ledgers.into_iter().enumerate() {
            science = science + ledger.total.science;
            let claim = self.cities[index].next_claim(ledger.total.culture, rules, &self.cities);
            let city = &mut self.cities[index];
            let report = city.settle(ledger, rules, claim);
            if let Some(id) = &report.completed {
                match rules.content.entries[id].source {
                    Source::Training { unit, .. } => self.civilians.enqueue(city.at, unit, 1),
                    _ => {
                        let grants = self
                            .effects
                            .acquire(&rules.content, id, Some(city.id), round)
                            .expect("validated building");
                        self.civilians.enqueue(city.at, UnitKind::Worker, grants);
                    }
                }
            }
            cities.push(report);
        }
        let research = self.research.settle(rules, cities.len(), science);
        for id in &research.completed {
            let grants = self
                .effects
                .acquire(&rules.content, id, None, round)
                .expect("validated technology");
            self.civilians
                .enqueue(self.cities[0].at, UnitKind::Worker, grants);
        }
        let improved = self.civilians.advance_projects();
        let spawned = self.civilians.deliver(view);
        let workers = view.workers()
            + spawned
                .iter()
                .filter(|unit| unit.kind == UnitKind::Worker)
                .count() as u32;
        Settlement {
            round,
            gold_added,
            gold: self.gold,
            workers,
            research,
            spawned,
            improved,
            cities,
        }
    }
}
