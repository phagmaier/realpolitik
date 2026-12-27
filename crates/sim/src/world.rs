mod checkpoint;
mod ruins;

pub use checkpoint::{Checkpoint, fingerprint};

use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::celebration::{Deposits, Townsfolk};
use crate::city::{
    CITY_SPACING, City, CityId, CityReport, CityView, WORK_RADIUS, accounts, check_purchase,
};
use crate::civilian::Civilians;
use crate::definition::{InvalidDefinition, Rules, UnitId, WorldDefinition, invalid};
use crate::exploration::{Exploration, MapView, Observation, UnitKind};
use crate::golden_age::Meter;
use crate::hex::Hex;
use crate::naming::Naming;
use crate::network::{Network, Paved};
use crate::passage::{Access, Rights, connections};
use crate::research::{Discoveries, Research};
use crate::resource::Holder;
use crate::treasury::Customer;
use crate::{
    ActorId, AgeReport, Census, Connection, Content, Effects, Happiness, Improved, Improvement,
    KnownLink, Ledger, Link, LinkId, Moves, PassageRight, Payment, ProductKind, Project, Quantity,
    ResearchReport, Resource, RoadCondition, Rulebook, SeenTile, Stocks, TileDefinition, Unit,
    UnitDefinition, Upkeep,
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
    ReleaseCitizen {
        city: CityId,
        tile: Hex,
    },
    BuyTile {
        city: CityId,
        tile: Hex,
    },
    BuyUnit {
        city: CityId,
        product: String,
    },
    Invest {
        city: CityId,
        building: String,
    },
    Improve {
        worker: UnitId,
        improvement: Improvement,
    },
    SetResearch {
        queue: Vec<String>,
    },
    GrantPassage(PassageRight),
    WithdrawPassage {
        link: LinkId,
        empire: ActorId,
    },
    EndTurn,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    Moved {
        unit: UnitId,
        at: Hex,
        spent: Moves,
        remaining: Moves,
        stopped_before: Option<Hex>,
    },
    SearchedRuins {
        unit: UnitId,
        at: Hex,
        find: String,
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
    CitizenReleased {
        city: CityId,
        tile: Hex,
    },
    TileBought {
        city: CityId,
        tile: Hex,
        cost: Quantity,
    },
    UnitBought {
        city: CityId,
        unit: Unit,
        cost: Quantity,
    },
    Invested {
        city: CityId,
        building: String,
        cost: Quantity,
        saved: Quantity,
    },
    ImprovementStarted(Project),
    ResearchSet {
        queue: VecDeque<String>,
    },
    PassageGranted(PassageRight),
    PassageWithdrawn {
        link: LinkId,
        empire: ActorId,
    },
    TurnEnded {
        actor: ActorId,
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
    IdleResearch,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Settlement {
    pub actor: ActorId,
    pub round: u32,
    pub gold_added: Quantity,
    pub gold: Quantity,
    pub payment: Box<Payment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub happiness: Option<Box<Happiness>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub golden_age: Option<Box<AgeReport>>,
    pub workers: u32,
    pub research: ResearchReport,
    pub spawned: Vec<Unit>,
    pub improved: Vec<Improved>,
    pub cities: Vec<CityReport>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Refusal {
    NotYourTurn,
    NoSuchUnit(UnitId),
    EmptyPath,
    NotAdjacent { from: Hex, to: Hex },
    Impassable(Hex),
    Occupied(Hex),
    InsufficientMovement(Hex),
    AlreadyThere,
    NoKnownWay(Hex),
    CannotExplore,
    NothingLeftToSee(UnitKind),
    NoSuchSettler(UnitId),
    NoSuchCity(CityId),
    NoSuchBuilding(String),
    AlreadyBuilt(String),
    QueuedTwice(String),
    NeverFinishes(String),
    OffTheMap(Hex),
    CityCenter,
    TooFarToWork { tile: Hex, distance: u32 },
    AlreadyLocked(Hex),
    NotLocked(Hex),
    TooClose,
    TooSmall,
    OneCity,
    NoResource(Resource),
    NotWorkable(Hex),
    NotOnBorder(Hex),
    InsufficientGold,
    NotForSale(String),
    NoRoom(UnitKind),
    NoBuildingQueued(String),
    InvestedBefore(String),
    NearlyDone(String),
    Locked(String),
    InvalidResearch(String),
    NotWorker(UnitId),
    AlreadyImproved(Hex),
    NoSuchImprovement(Improvement),
    WrongTerrain(Hex),
    NoDeposit(Hex),
    YieldLimit(Hex),
    NoSuchLink(LinkId),
    NotController(LinkId),
    AlwaysOpen(LinkId),
    NotMet(ActorId),
    NoPassage { link: LinkId, empire: ActorId },
    RoundBegan(u32),
    ForeignLand(Hex),
}

impl fmt::Display for Refusal {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Refusal::NotYourTurn => formatter.write_str("not your turn"),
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
            Refusal::AlreadyThere => write!(formatter, "the unit is already there"),
            Refusal::NoKnownWay(tile) => write!(formatter, "no known way leads to {tile}"),
            Refusal::CannotExplore => write!(formatter, "only scouts and warriors explore"),
            Refusal::NothingLeftToSee(UnitKind::Warrior) => {
                write!(formatter, "nothing near your cities is left to see")
            }
            Refusal::NothingLeftToSee(_) => write!(formatter, "nothing in reach is left to see"),
            Refusal::NoSuchSettler(UnitId(id)) => write!(formatter, "there is no settler {id}"),
            Refusal::NoSuchCity(CityId(id)) => write!(formatter, "there is no city {id}"),
            Refusal::NoSuchBuilding(id) => write!(formatter, "there is no building {id:?}"),
            Refusal::AlreadyBuilt(id) => write!(formatter, "the city already has {id:?}"),
            Refusal::QueuedTwice(id) => write!(formatter, "{id:?} is queued twice"),
            Refusal::NeverFinishes(id) => {
                write!(formatter, "{id:?} never finishes; queue it last")
            }
            Refusal::OffTheMap(tile) => write!(formatter, "{tile} is off the map"),
            Refusal::CityCenter => write!(formatter, "the city center is always worked"),
            Refusal::TooFarToWork { tile, distance } => write!(
                formatter,
                "{tile} is {distance} hexes from the city; citizens work within {WORK_RADIUS}"
            ),
            Refusal::AlreadyLocked(tile) => write!(formatter, "{tile} is already locked"),
            Refusal::NotLocked(tile) => write!(formatter, "{tile} is not locked"),
            Refusal::TooClose => write!(formatter, "cities must be at least four hexes apart"),
            Refusal::TooSmall => write!(formatter, "training a settler requires four citizens"),
            Refusal::OneCity => write!(formatter, "a city-state keeps to one city"),
            Refusal::NoResource(resource) => {
                write!(formatter, "this city has no {:?} to spare", resource.id())
            }
            Refusal::NotWorkable(at) => write!(
                formatter,
                "{at} must be an owned tile outside the city center"
            ),
            Refusal::NotOnBorder(at) => write!(
                formatter,
                "{at} must be unowned and on the city's border within three hexes"
            ),
            Refusal::InsufficientGold => write!(formatter, "not enough gold"),
            Refusal::NotForSale(id) => write!(formatter, "gold cannot buy {id:?}; it buys units"),
            Refusal::NoRoom(_) => write!(formatter, "there is no free hex for a new unit"),
            Refusal::NoBuildingQueued(id) => {
                write!(formatter, "{id:?} is not a building in this queue")
            }
            Refusal::InvestedBefore(id) => {
                write!(formatter, "the city has already invested in {id:?}")
            }
            Refusal::NearlyDone(id) => {
                write!(formatter, "{id:?} is too nearly done to invest in")
            }
            Refusal::Locked(id) => write!(formatter, "research {id:?} first"),
            Refusal::InvalidResearch(problem) => formatter.write_str(problem),
            Refusal::NotWorker(UnitId(id)) => write!(formatter, "unit {id} is not a worker"),
            Refusal::AlreadyImproved(at) => write!(formatter, "{at} is already improved"),
            Refusal::NoSuchImprovement(improvement) => {
                write!(formatter, "there is no improvement {:?}", improvement.id())
            }
            Refusal::WrongTerrain(at) => write!(formatter, "unsuitable terrain at {at}"),
            Refusal::NoDeposit(at) => {
                write!(formatter, "{at} has no deposit that it would connect")
            }
            Refusal::YieldLimit(at) => write!(formatter, "improvement exceeds yield limit at {at}"),
            Refusal::NoSuchLink(link) => write!(formatter, "you know of no link {link}"),
            Refusal::NotController(link) => write!(formatter, "you do not control link {link}"),
            Refusal::AlwaysOpen(link) => write!(
                formatter,
                "link {link} belongs to a city-state, so it is open to everyone"
            ),
            Refusal::NotMet(ActorId(id)) => write!(formatter, "you have not met empire {id}"),
            Refusal::NoPassage {
                link,
                empire: ActorId(empire),
            } => write!(formatter, "empire {empire} has no passage over link {link}"),
            Refusal::RoundBegan(round) => write!(formatter, "round {round} has already begun"),
            Refusal::ForeignLand(at) => write!(formatter, "{at} belongs to another empire"),
        }
    }
}

impl std::error::Error for Refusal {}

#[derive(Clone, Debug)]
pub struct World {
    rules: Rules,
    naming: Vec<Naming>,
    city_states: BTreeSet<ActorId>,
    round: u32,
    seat: usize,
    actors: Vec<Actor>,
    rights: Rights,
    census: Option<Census>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Position<'a> {
    round: u32,
    seat: usize,
    actors: Cow<'a, [Actor]>,
    improvements: Vec<Improved>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    searched_ruins: BTreeSet<Hex>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    roads: Vec<Road>,
    #[serde(default, skip_serializing_if = "Rights::is_empty")]
    passage_rights: Cow<'a, Rights>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    census: Option<Census>,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Road {
    at: Hex,
    condition: RoadCondition,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Actor {
    empire: Empire,
    exploration: Exploration,
    #[serde(skip)]
    routes: Routes,
}

#[derive(Clone, Debug, Default)]
struct Routes {
    links: Arc<[KnownLink]>,
    connections: Vec<Connection>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Empire {
    gold: Quantity,
    effects: Effects,
    cities: Vec<City>,
    #[serde(default, skip_serializing_if = "Meter::is_empty")]
    meter: Meter,
    research: Research,
    civilians: Civilians,
}

impl World {
    pub fn new(definition: &WorldDefinition, content: Content) -> Result<Self, InvalidDefinition> {
        let rules = definition.rules(content)?;
        let naming = definition.naming(&rules.book.content)?;
        let mut actors = Vec::new();
        for ((exploration, effects), naming) in definition.starts(&rules)?.into_iter().zip(&naming)
        {
            let mut civilians = Civilians::new(&exploration.view);
            let mut cities = Vec::new();
            let own = definition.cities.iter();
            let own = own.filter(|city| city.owner == exploration.view.actor);
            for (city, id) in own.zip((1..).map(CityId)) {
                let mut new = City::new(id, naming.city(id), city.at, &exploration.view, &cities);
                for &at in &city.land {
                    new.claim(at);
                }
                cities.push(new.with_population(city.population.get().into()));
            }
            if effects.workers_granted() > 0 {
                let start = if let Some(capital) = cities.first() {
                    capital.at
                } else if exploration.view.actor == definition.actor {
                    definition.settler.at
                } else {
                    exploration
                        .view
                        .units
                        .iter()
                        .find(|u| u.kind == UnitKind::Settler)
                        .or_else(|| exploration.view.units.first())
                        .ok_or_else(|| InvalidDefinition {
                            field: format!("rivals[{}].sources", actors.len() - 1),
                            problem: "a worker grant needs a starting unit".into(),
                        })?
                        .at
                };
                civilians.enqueue_workers(start, effects.workers_granted());
            }
            actors.push(Actor {
                empire: Empire {
                    gold: Quantity::ZERO,
                    effects,
                    cities,
                    meter: Meter::default(),
                    research: Research::default(),
                    civilians,
                },
                exploration,
                routes: Routes::default(),
            });
        }
        let mut world = World {
            rights: Rights::default(),
            rules,
            naming,
            city_states: definition.city_state_seats(),
            round: 1,
            seat: 0,
            actors,
            census: None,
        };
        for city in &definition.cities {
            world.rules.set_road(city.at, Some(RoadCondition::Complete));
        }
        let granted = world.grant_from_the_start(&definition.passage_rights)?;
        for seat in 0..world.actors.len() {
            world.seat = seat;
            world.look_around();
            if let Some(hexes) = granted.get(&world.map().actor) {
                world.recall_roads(hexes);
            }
            let actor = &mut world.actors[seat];
            let spawned = actor.empire.civilians.deliver(&actor.exploration.view);
            if !spawned.is_empty() {
                actor.exploration.view.units.extend(spawned);
                world.look_around();
            }
        }
        world.seat = 0;
        world.reveal_and_find_routes();
        Ok(world)
    }

    fn grant_from_the_start(
        &mut self,
        rights: &[PassageRight],
    ) -> Result<BTreeMap<ActorId, BTreeSet<Hex>>, InvalidDefinition> {
        let network = self.true_network();
        let mut granted = BTreeMap::<_, BTreeSet<_>>::new();
        for (index, right) in rights.iter().enumerate() {
            let refuse = |name: &str, problem: &str| {
                let field = format!("passage_rights[{index}].{name}");
                Err(invalid(field, problem.into()))
            };
            let Some(link) = network.link(right.link) else {
                return refuse("link", &format!("no link {}", right.link));
            };
            let Some(controller) = link.controller else {
                return refuse("link", "nobody controls it, so anyone may use it");
            };
            if self.city_states.contains(&controller) {
                return refuse("link", "a city-state controls it, so anyone may use it");
            }
            if controller == right.empire {
                return refuse("empire", "it controls the link itself");
            }
            if !self.is_seat(right.empire) {
                return refuse("empire", "unknown actor");
            }
            if right.until.is_some_and(|end| end <= 1) {
                return refuse("until", "a right that ends must last through round 1");
            }
            if self.rights.over(link, right.empire, 1).is_some() {
                return refuse("link", "this right is listed twice");
            }
            let rules = &self.rules;
            let beside = |at| rules.roads_beside(at);
            self.rights.grant(link, right.empire, right.until, beside);
            let known = granted.entry(controller).or_default();
            known.extend(link.steps().flat_map(|(from, to)| [from, to]));
        }
        Ok(granted)
    }

    fn is_seat(&self, actor: ActorId) -> bool {
        let mut seats = self.actors.iter();
        seats.any(|seat| seat.exploration.view.actor == actor)
    }

    fn city_over(&self, at: Hex) -> Option<(ActorId, &City)> {
        self.actors.iter().find_map(|actor| {
            let city = actor.empire.cities.iter().find(|city| city.holds(at))?;
            Some((actor.exploration.view.actor, city))
        })
    }

    fn true_network(&self) -> Network {
        let roads = self.rules.roads().map(|(at, condition)| {
            let city = self.city_over(at);
            let road = Paved {
                owner: city.map(|(owner, _)| owner),
                is_center: city.is_some_and(|(_, city)| city.at == at),
                condition,
            };
            (at, road)
        });
        Network::derive(roads.collect())
    }

    pub fn position(&self) -> Position<'_> {
        Position {
            round: self.round,
            seat: self.seat,
            actors: Cow::Borrowed(&self.actors),
            improvements: self
                .rules
                .improved
                .iter()
                .map(|(&at, &improvement)| Improved { at, improvement })
                .collect(),
            searched_ruins: self.rules.searched_ruins.clone(),
            roads: self
                .rules
                .roads()
                .map(|(at, condition)| Road { at, condition })
                .collect(),
            passage_rights: Cow::Borrowed(&self.rights),
            census: self.census,
        }
    }

    pub fn restore(
        definition: &WorldDefinition,
        content: Content,
        position: Position<'_>,
    ) -> Result<Self, String> {
        let mut rules = definition.rules(content).map_err(|e| e.to_string())?;
        let naming = definition
            .naming(&rules.book.content)
            .map_err(|e| e.to_string())?;
        let mut actors = position.actors.into_owned();
        if position.round == 0
            || position.seat >= actors.len()
            || !definition
                .seats()
                .eq(actors.iter().map(|a| a.exploration.view.actor))
        {
            return Err("invalid saved round or seats".into());
        }
        let census = position.census.as_ref();
        rules.book.check_census(census, position.round)?;
        let initial: Vec<_> = rules.roads().map(|(at, _)| at).collect();
        for &at in &initial {
            rules.set_road(at, None);
        }
        for Road { at, condition } in position.roads {
            let tile = rules.tile(at);
            if !rules.size.contains(at) || tile.terrain.land_cost().is_none() || tile.road.is_some()
            {
                return Err(format!("invalid saved road at {at}"));
            }
            rules.set_road(at, Some(condition));
        }
        if let Some(at) = initial.iter().find(|&&at| rules.tile(at).road.is_none()) {
            return Err(format!("the saved road at {at} is missing"));
        }
        for at in position.searched_ruins {
            if !rules.empty_ruins(at) {
                return Err(format!("invalid saved ruins at {at}: none were there"));
            }
        }
        let mut improved = BTreeSet::new();
        for change in position.improvements {
            let invalid =
                |problem| format!("invalid saved improvement at {}: {problem}", change.at);
            if !rules.size.contains(change.at) {
                return Err(invalid(Refusal::OffTheMap(change.at)));
            }
            if rules.book.is_road(change.improvement) {
                return Err(invalid(Refusal::NoSuchImprovement(change.improvement)));
            }
            if !improved.insert(change.at) {
                return Err(format!(
                    "saved improvement at {} is listed twice",
                    change.at
                ));
            }
            rules.improve(change).map_err(invalid)?;
        }
        let is_used = |tile: &&TileDefinition| tile.improvement.is_some() || tile.road.is_some();
        let mut untouched = rules.tiles.values().filter(|tile| tile.ruins);
        if let Some(tile) = untouched.find(is_used) {
            return Err(format!(
                "nobody has searched the saved ruins at {}",
                tile.at
            ));
        }
        let mut stacks = BTreeMap::<Hex, Vec<(ActorId, UnitKind)>>::new();
        let mut owned = BTreeSet::new();
        let mut names = BTreeSet::new();
        for (seat, actor) in actors.iter_mut().enumerate() {
            let empire = &actor.empire;
            let map = &actor.exploration.view;
            empire.effects.validate(&rules.book.content)?;
            let is_own = |city: &CityId| empire.cities.iter().any(|own| own.id == *city);
            let mut built_in = empire.effects.cities_with_buildings();
            if let Some(city) = built_in.find(|city| !is_own(city)) {
                return Err(format!("buildings: no saved city {}", city.0));
            }
            if empire.gold < Quantity::ZERO {
                return Err(format!("saved seat {}: gold is below zero", map.actor.0));
            }
            let identity = seat.checked_sub(1 + definition.rivals.len());
            let identity = identity.map(|index| definition.city_states[index].identity.as_str());
            if empire.effects.city_state(&rules.book.content) != identity {
                return Err(format!("wrong saved city-state for seat {}", map.actor.0));
            }
            if identity.is_some() && empire.cities.len() != 1 {
                return Err(format!("saved seat {}: {}", map.actor.0, Refusal::OneCity));
            }
            empire
                .research
                .validate(&rules.book.content, &empire.effects)?;
            empire
                .civilians
                .validate(map, &rules.book, &empire.cities)?;
            for unit in &map.units {
                let stack = stacks.entry(unit.at).or_default();
                if stack
                    .iter()
                    .any(|&(owner, kind)| owner != map.actor || kind.same_slot(unit.kind))
                {
                    return Err(format!(
                        "invalid saved unit {}: {} is occupied",
                        unit.id.0, unit.at
                    ));
                }
                if rules.tile(unit.at).ruins {
                    return Err(format!(
                        "invalid saved unit {}: nobody has searched the ruins at {}",
                        unit.id.0, unit.at
                    ));
                }
                stack.push((map.actor, unit.kind));
            }
            for project in empire.civilians.projects.values() {
                let tile = rules.tile(project.at);
                rules
                    .book
                    .improved(tile, project.improvement)
                    .map_err(|e| {
                        format!("invalid saved project for worker {}: {e}", project.worker.0)
                    })?;
            }
            if map.size != rules.size {
                return Err("saved map size disagrees with the initial world".into());
            }
            for (index, city) in empire.cities.iter().enumerate() {
                if city.id.0 as usize != index + 1
                    || !city.territory.contains(&city.at)
                    || !rules.tile(city.at).has_road()
                {
                    return Err(format!("invalid saved city at {}", city.at));
                }
                if !names.insert(city.name.clone()) {
                    return Err(format!("two saved cities are named {:?}", city.name));
                }
                for &at in &city.territory {
                    if !rules.size.contains(at)
                        || city.at.distance(at) > u32::from(WORK_RADIUS)
                        || !owned.insert(at)
                    {
                        return Err(format!("invalid saved territory at {at}"));
                    }
                }
                rules
                    .book
                    .check_queue(
                        &city.queue,
                        city.id,
                        city.population(),
                        &city.queue,
                        &empire.effects,
                        &Stocks::new(),
                    )
                    .map_err(|e| format!("invalid saved queue in city {}: {e}", city.id.0))?;
                city.check_investments(&rules.book, &empire.effects)?;
                let asks = identity.is_none();
                city.festivity
                    .check(&rules.book, asks, position.round)
                    .map_err(|e| format!("invalid saved celebration in city {}: {e}", city.id.0))?;
            }
            empire
                .meter
                .check(&rules.book, &empire.effects, position.round)
                .map_err(|e| format!("invalid saved golden age of seat {}: {e}", map.actor.0))?;
            let is_rival = |it| it != map.actor && definition.seats().any(|seat| seat == it);
            for (&at, seen) in &map.tiles {
                let tile = rules.tile(at);
                let never_laid = seen.tile.road.is_some() && tile.road.is_none();
                let had_ruins = tile.ruins || rules.searched_ruins.contains(&at);
                let problem = if !rules.size.contains(at) {
                    Some("off the map")
                } else if never_laid {
                    Some("no road was laid there")
                } else if !(1..=position.round).contains(&seen.last_seen) {
                    Some("seen in no round so far")
                } else if seen.foreign_owner.is_some_and(|owner| !is_rival(owner)) {
                    Some("no such foreign owner")
                } else if seen.tile.resource != tile.resource {
                    Some("wrong resource")
                } else if seen.tile.wonder != tile.wonder {
                    Some("wrong natural wonder")
                } else if seen.tile.ruins && !had_ruins || !seen.tile.ruins && tile.ruins {
                    Some("wrong ruins")
                } else {
                    None
                };
                if let Some(problem) = problem {
                    return Err(format!("invalid saved memory of {at}: {problem}"));
                }
                rules
                    .book
                    .check_improvement(&seen.tile)
                    .map_err(|e| format!("invalid saved memory of {}: {e}", seen.tile.at))?;
            }
            let exploration = &mut actor.exploration;
            exploration.update_sight(&rules, &actor.empire.cities);
            exploration.map_everything_remembered(&actor.empire.cities);
        }
        let mut world = Self {
            rules,
            naming,
            city_states: definition.city_state_seats(),
            round: position.round,
            seat: position.seat,
            actors,
            rights: position.passage_rights.into_owned(),
            census: position.census,
        };
        let owner = |at| {
            let has_road = world.rules.tile(at).road.is_some();
            let (owner, _) = world.city_over(at).filter(|_| has_road)?;
            Some(owner)
        };
        world.rights.validate(owner, |actor| world.is_seat(actor))?;
        world.reveal_and_find_routes();
        Ok(world)
    }

    pub fn round(&self) -> u32 {
        self.round
    }

    pub fn rulebook(&self) -> &Rulebook {
        &self.rules.book
    }

    pub fn seat(&self) -> usize {
        self.seat
    }

    pub(crate) fn move_and_reveal(&mut self, index: usize, unit: Unit) {
        self.actors[self.seat].exploration.view.units[index] = unit;
        self.reveal();
    }

    fn reveal(&mut self) {
        if self.look_around() {
            self.find_routes();
        }
    }

    fn reveal_and_find_routes(&mut self) {
        self.look_around();
        self.find_routes();
    }

    fn look_around(&mut self) -> bool {
        let (earlier, rest) = self.actors.split_at_mut(self.seat);
        let (active, later) = rest.split_first_mut().unwrap();
        let exploration = &mut active.exploration;
        exploration.update_sight(&self.rules, &active.empire.cities);
        exploration.reveal(&self.rules, self.round);
        let map = &mut exploration.view;
        for unit in map.units.iter().filter(|u| u.kind == UnitKind::Settler) {
            let mut centers = active.empire.cities.iter().chain(
                earlier
                    .iter()
                    .chain(later.iter())
                    .flat_map(|a| &a.empire.cities),
            );
            if centers.any(|city| unit.at.distance(city.at) < CITY_SPACING) {
                map.blocked_sites.insert(unit.at);
            }
        }
        for other in earlier.iter_mut().chain(later) {
            let foreign = &other.exploration.view;
            let owner = foreign.actor;
            if map
                .units
                .iter()
                .any(|unit| foreign.visible.contains(&unit.at))
            {
                other.exploration.met.insert(map.actor);
            }
            for unit in &foreign.units {
                if map.visible.contains(&unit.at) {
                    exploration.met.insert(owner);
                    map.contacts.push(UnitDefinition {
                        owner,
                        id: unit.id,
                        kind: unit.kind,
                        at: unit.at,
                    });
                }
            }
            for city in &other.empire.cities {
                for &at in city.territory.intersection(&map.visible) {
                    exploration.met.insert(owner);
                    map.borders.push((at, owner));
                    if let Some(seen) = map.tiles.get_mut(&at) {
                        seen.foreign_owner = Some(owner);
                        seen.foreign_city = (at == city.at).then(|| city.name.clone());
                    }
                }
            }
        }
        let cities = &active.empire.cities;
        let changes = exploration.unmapped_roads(&exploration.view.visible, cities);
        exploration.map_roads(&changes);
        !changes.is_empty()
    }

    fn find_routes(&mut self) {
        let covered = self.rights.hexes_open_to(self.map().actor, self.round);
        let meeting = covered.iter().flat_map(|&at| self.rules.roads_beside(at));
        self.recall_roads(&covered.iter().copied().chain(meeting).collect());
        let (connections, used) = loop {
            let links = self.links_with(&BTreeSet::new());
            let connections = connections(&links, |_| true, self.places());
            let used: BTreeSet<_> = connections.iter().flat_map(Connection::links).collect();
            let used = links.iter().filter(|known| used.contains(&known.link.id));
            let used: BTreeSet<_> = used
                .flat_map(|known| known.link.hexes.iter().copied())
                .collect();
            if !self.recall_roads(&used) {
                break (connections, used);
            }
        };
        let informed = covered.into_iter().chain(used).collect();
        self.actors[self.seat].routes = Routes {
            links: self.links_with(&informed).into(),
            connections,
        };
    }

    fn recall_roads(&mut self, hexes: &BTreeSet<Hex>) -> bool {
        let out_of_sight = hexes.difference(&self.map().visible);
        let present: Vec<_> = out_of_sight
            .map(|&at| {
                let city = self.city_over(at);
                let center = city.filter(|(_, city)| city.at == at);
                let seen = SeenTile {
                    tile: self.rules.tile(at),
                    last_seen: self.round,
                    foreign_owner: city.map(|(owner, _)| owner),
                    foreign_city: center.map(|(_, city)| city.name.clone()),
                };
                (at, seen)
            })
            .collect();
        let actor = &mut self.actors[self.seat];
        let exploration = &mut actor.exploration;
        for (at, now) in present {
            exploration.met.extend(now.foreign_owner);
            let seen = exploration.view.tiles.entry(at);
            let seen = seen.or_insert_with(|| now.clone());
            seen.tile.road = now.tile.road;
            seen.tile.ruins &= now.tile.road.is_none() && now.foreign_city.is_none();
            seen.foreign_owner = now.foreign_owner;
            seen.foreign_city = now.foreign_city;
        }
        let changes = exploration.unmapped_roads(hexes, &actor.empire.cities);
        exploration.map_roads(&changes);
        !changes.is_empty()
    }

    fn links_with(&self, informed: &BTreeSet<Hex>) -> Vec<KnownLink> {
        let exploration = &self.actors[self.seat].exploration;
        let actor = exploration.view.actor;
        let access = self.access(actor, self.round);
        access.known_links(&exploration.network, informed)
    }

    fn access(&self, actor: ActorId, round: u32) -> Access<'_> {
        Access {
            rights: &self.rights,
            actor,
            round,
            city_states: &self.city_states,
        }
    }

    fn places(&self) -> impl Iterator<Item = (Hex, u32)> {
        let cities = self.actors[self.seat].empire.cities.iter();
        cities.map(|city| (city.at, city.population()))
    }

    fn connections(&self) -> Vec<Connection> {
        let found = self.actors[self.seat].routes.connections.iter().cloned();
        found
            .zip(self.places())
            .map(|(connection, (_, population))| connection.for_population(population))
            .collect()
    }

    fn connections_next_round(&self) -> Vec<Connection> {
        let actor = &self.actors[self.seat];
        let map = &actor.exploration.view;
        let mut links = actor.routes.links.to_vec();
        let access = self.access(map.actor, self.round + 1);
        for known in &mut links {
            known.permitted = access.permits(&known.link);
        }
        connections(&links, |known| map.is_certain(known), self.places())
    }

    fn discoveries(&self) -> Discoveries {
        let met = &self.actors[self.seat].exploration.met;
        self.actors
            .iter()
            .filter_map(|actor| {
                let id = actor.exploration.view.actor;
                if !met.contains(&id) || self.city_states.contains(&id) {
                    return None;
                }
                let known = self
                    .rules
                    .book
                    .technologies()
                    .filter(|tech| actor.empire.effects.has(tech))
                    .map(str::to_owned)
                    .collect();
                Some((id, known))
            })
            .collect()
    }

    fn known_identities(&self) -> [BTreeMap<ActorId, String>; 2] {
        let own = &self.actors[self.seat].exploration;
        let (city_states, civilizations) = self
            .actors
            .iter()
            .zip(&self.naming)
            .map(|(actor, naming)| (actor.exploration.view.actor, naming.identity.clone()))
            .filter(|(id, _)| *id == own.view.actor || own.met.contains(id))
            .partition(|(id, _)| self.city_states.contains(id));
        [civilizations, city_states]
    }

    pub fn apply(&mut self, order: &Order) -> Result<Vec<Event>, Refusal> {
        self.apply_with_steps(order, |_, _, _| {})
    }

    pub fn apply_with_steps(
        &mut self,
        order: &Order,
        step: impl FnMut(&World, Hex, Unit),
    ) -> Result<Vec<Event>, Refusal> {
        let actor = &mut self.actors[self.seat];
        match order {
            Order::Move { unit, path } => self.move_unit(*unit, path, step),
            Order::FoundCity { settler } => {
                let (city, at) = actor.found_city(*settler, &self.naming[self.seat])?;
                self.rules.set_road(at, Some(RoadCondition::Complete));
                self.reveal();
                Ok(vec![Event::CityFounded { city, at }])
            }
            Order::SetProduction { city, queue } => {
                let resources = self.supplied_city(*city)?.1;
                let actor = &mut self.actors[self.seat];
                actor.set_production(*city, queue, &self.rules.book, &resources)
            }
            Order::LockCitizen { city, tile } => actor.lock_citizen(*city, *tile),
            Order::ReleaseCitizen { city, tile } => actor.release_citizen(*city, *tile),
            Order::BuyTile { city, tile } => {
                let events = actor.buy_tile(*city, *tile)?;
                self.reveal();
                Ok(events)
            }
            Order::BuyUnit { city, product } => {
                let events = self.buy_unit(*city, product)?;
                self.reveal();
                Ok(events)
            }
            Order::Invest { city, building } => actor.invest(*city, building, &self.rules.book),
            Order::Improve {
                worker,
                improvement,
            } => {
                let map = &mut actor.exploration.view;
                let index = map.unit_index(*worker)?;
                let cities = actor.empire.cities.iter();
                let cities = cities.map(|city| (city.at, &city.territory));
                let ground = map.ground(map.units[index].at, cities);
                let project = actor.empire.civilians.start(
                    &mut map.units[index],
                    *improvement,
                    ground,
                    &self.rules,
                    &actor.empire.effects,
                )?;
                Ok(vec![Event::ImprovementStarted(project)])
            }
            Order::SetResearch { queue } => {
                let ordered = self
                    .rules
                    .book
                    .content
                    .research_order(queue, |id| actor.empire.effects.has(id))
                    .map_err(Refusal::InvalidResearch)?;
                actor.empire.research.queue = ordered.clone();
                Ok(vec![Event::ResearchSet { queue: ordered }])
            }
            Order::GrantPassage(right) => {
                let link = self.controlled(right.link)?;
                if self.city_states.contains(&self.map().actor) {
                    return Err(Refusal::AlwaysOpen(right.link));
                }
                if !self.met().contains(&right.empire) {
                    return Err(Refusal::NotMet(right.empire));
                }
                if let Some(end) = right.until.filter(|&end| end <= self.round) {
                    return Err(Refusal::RoundBegan(end));
                }
                let beside = |at| self.rules.roads_beside(at);
                self.rights.grant(&link, right.empire, right.until, beside);
                Ok(vec![Event::PassageGranted(right.clone())])
            }
            &Order::WithdrawPassage { link: id, empire } => {
                let link = self.controlled(id)?;
                if self.rights.over(&link, empire, self.round).is_none() {
                    return Err(Refusal::NoPassage { link: id, empire });
                }
                let beside = |at| self.rules.roads_beside(at);
                self.rights.withdraw(&link, empire, beside);
                Ok(vec![Event::PassageWithdrawn { link: id, empire }])
            }
            Order::EndTurn => Ok(vec![Event::TurnEnded {
                actor: self.map().actor,
                round: self.round,
                unresolved: self.unresolved_decisions(),
            }]),
        }
    }

    fn buy_unit(&mut self, id: CityId, product: &str) -> Result<Vec<Event>, Refusal> {
        let (city, resources) = self.supplied_city(id)?;
        let Actor {
            empire,
            exploration,
            ..
        } = &self.actors[self.seat];
        let book = &self.rules.book;
        let (kind, cost, at) = book.hire(
            product,
            &Customer {
                city: id,
                at: city.at,
                population: city.population(),
                gold: empire.gold,
                effects: &empire.effects,
                resources: &resources,
                map: &exploration.view,
            },
        )?;
        let supplied_by = book.needed_by(kind).map(|_| id);
        let Actor {
            empire,
            exploration,
            ..
        } = &mut self.actors[self.seat];
        empire.gold = empire.gold - cost;
        city_mut(&mut empire.cities, id)?.send_off(ProductKind::Unit(kind));
        let unit = empire.civilians.hire(kind, at, supplied_by);
        exploration.view.units.push(unit);
        Ok(vec![Event::UnitBought {
            city: id,
            unit,
            cost,
        }])
    }

    fn controlled(&self, id: LinkId) -> Result<Link, Refusal> {
        let exploration = &self.actors[self.seat].exploration;
        let link = exploration
            .network
            .link(id)
            .ok_or(Refusal::NoSuchLink(id))?;
        if link.controller != Some(exploration.view.actor) {
            return Err(Refusal::NotController(id));
        }
        Ok(link.clone())
    }

    pub fn links(&self) -> &[KnownLink] {
        &self.actors[self.seat].routes.links
    }

    pub fn city_connections(&self) -> impl Iterator<Item = (CityId, Hex, &Connection)> {
        let Actor { empire, routes, .. } = &self.actors[self.seat];
        let cities = empire.cities.iter().zip(&routes.connections);
        cities.map(|(city, connection)| (city.id, city.at, connection))
    }

    pub fn capital(&self) -> Option<Hex> {
        let cities = &self.actors[self.seat].empire.cities;
        cities.first().map(|city| city.at)
    }

    pub fn center_of(&self, id: CityId) -> Option<Hex> {
        let mut cities = self.actors[self.seat].empire.cities.iter();
        cities.find(|city| city.id == id).map(|city| city.at)
    }

    pub fn map(&self) -> &MapView {
        &self.actors[self.seat].exploration.view
    }

    pub fn met(&self) -> &BTreeSet<ActorId> {
        &self.actors[self.seat].exploration.met
    }

    pub fn visible_to(&self, seat: usize, at: Hex) -> bool {
        self.actors[seat].exploration.view.visible.contains(&at)
    }

    pub fn pending(&self) -> &VecDeque<crate::Delivery> {
        &self.actors[self.seat].empire.civilians.pending
    }

    pub fn observe(&self) -> Observation {
        let Actor {
            empire,
            exploration,
            routes,
        } = &self.actors[self.seat];
        let actor = exploration.view.actor;
        let discoveries = self.discoveries();
        let (cities, happiness) = self.city_views();
        let science = cities
            .iter()
            .fold(Quantity::ZERO, |sum, city| sum + city.output.science);
        let [civilizations, city_states] = self.known_identities();
        Observation {
            round: self.round,
            gold: empire.gold,
            upkeep: empire.upkeep(&self.rules, self.map().units.len()),
            workers: self.map().workers(),
            effects: empire.effects.clone(),
            research: empire.research.view(
                &self.rules.book,
                cities.len(),
                &empire.effects,
                science,
                &discoveries,
            ),
            discoveries,
            civilizations,
            city_states,
            projects: empire.civilians.projects.values().copied().collect(),
            pending: empire.civilians.pending.clone(),
            census: self.census,
            happiness,
            golden_age: empire.meter.view(
                &self.rules.book,
                &empire.effects,
                happiness.as_ref(),
                cities.len(),
                self.round,
            ),
            cities,
            passage_rights: self.rights.concerning(actor, &routes.links, self.round),
            links: routes.links.clone(),
            map: self.map().clone(),
            network: exploration.network.clone(),
            rights: self.rights.of(actor),
        }
    }

    pub fn effects(&self) -> &Effects {
        &self.actors[self.seat].empire.effects
    }

    fn supplied_city(&self, id: CityId) -> Result<(&City, Stocks), Refusal> {
        let empire = &self.actors[self.seat].empire;
        let connections = self.connections();
        let mut resources = empire.stocks(&self.rules, &self.map().units, &connections);
        let index = empire.cities.iter().position(|city| city.id == id);
        let index = index.ok_or(Refusal::NoSuchCity(id))?;
        Ok((&empire.cities[index], resources.swap_remove(index)))
    }

    fn city_views(&self) -> (Vec<CityView>, Option<Happiness>) {
        let empire = &self.actors[self.seat].empire;
        let connections = self.connections();
        let resources = empire.stocks(&self.rules, &self.map().units, &connections);
        let (accounts, happiness) = accounts(
            &self.rules,
            &empire.effects,
            &empire.cities,
            &connections,
            &resources,
            self.round + 1,
            self.census.as_ref(),
        );
        let score = happiness.map(|it| it.score);
        let discontent = score.map(|score| self.rules.book.discontent(score));
        let discontent = discontent.unwrap_or_default();
        let around = connections.into_iter().zip(resources);
        let cities = empire.cities.iter().zip(accounts).zip(around);
        let views = cities.map(|((city, account), (connection, resources))| {
            city.view(&empire.effects, account, connection, resources, discontent)
        });
        (views.collect(), happiness)
    }

    pub fn inspect_city(&self, id: CityId) -> Result<CityView, Refusal> {
        let mut cities = self.city_views().0.into_iter();
        let city = cities.find(|city| city.city == id);
        city.ok_or(Refusal::NoSuchCity(id))
    }

    pub fn explain_city(&self, id: CityId) -> Result<Ledger, Refusal> {
        let city = self.inspect_city(id)?;
        Ok(Ledger {
            total: city.output,
            lines: city.sources,
        })
    }

    fn hold_census(&mut self) {
        let book = &self.rules.book;
        let Some(every) = book.rounds_between_censuses() else {
            return;
        };
        if !self.round.is_multiple_of(every) {
            return;
        }
        let empires = self.actors.iter().map(|actor| &actor.empire);
        let empires = empires.filter(|empire| book.has_happiness(&empire.effects));
        let cities = empires.flat_map(|empire| {
            empire.cities.iter().map(|city| {
                let account = city.account(&self.rules, &empire.effects, false, self.round);
                let output = account.full_output;
                let made = book.before_upkeep(&empire.effects, city.id, output);
                (city.population(), made)
            })
        });
        let smallest = book.citizens_counted().unwrap_or_default();
        self.census = Some(Census::take(self.round, smallest, cities));
    }

    pub fn preview_settlement(&self) -> Settlement {
        self.actors[self.seat].empire.clone().settle(
            &self.rules,
            self.map(),
            self.round + 1,
            &self.discoveries(),
            self.connections_next_round(),
            self.census.as_ref(),
        )
    }

    pub fn begin_turn(&mut self, seat: usize, round: u32) -> Settlement {
        self.seat = seat;
        self.round = round;
        if seat == 0 {
            self.hold_census();
        }
        self.reveal_and_find_routes();
        let discoveries = self.discoveries();
        let connections = self.connections();
        let actor = &mut self.actors[seat];
        let settlement = actor.empire.settle(
            &self.rules,
            &actor.exploration.view,
            round,
            &discoveries,
            connections,
            self.census.as_ref(),
        );
        for &change in &settlement.improved {
            self.rules
                .improve(change)
                .expect("checked when the work began");
        }
        let units = &mut actor.exploration.view.units;
        let disbanded = settlement.payment.disbanded;
        units.retain(|unit| Some(unit.id) != disbanded.map(|gone| gone.id));
        units.extend_from_slice(&settlement.spawned);
        actor.exploration.refresh(&actor.empire.civilians.projects);
        let land_grew = settlement.cities.iter().any(|city| city.claimed.is_some());
        let units_changed = !settlement.spawned.is_empty() || disbanded.is_some();
        if land_grew || units_changed || !settlement.improved.is_empty() {
            self.reveal();
        }
        settlement
    }

    pub fn unresolved_decisions(&self) -> Vec<Unresolved> {
        let idle_units = self
            .map()
            .units
            .iter()
            .filter(|unit| unit.movement > Moves::ZERO)
            .map(|unit| match unit.kind {
                UnitKind::Settler => Unresolved::IdleSettler { settler: unit.id },
                _ => Unresolved::IdleUnit { unit: unit.id },
            });
        let empty_queues = self.actors[self.seat]
            .empire
            .cities
            .iter()
            .filter(|city| city.queue.is_empty())
            .map(|city| Unresolved::EmptyQueue { city: city.id });
        idle_units
            .chain(empty_queues)
            .chain(self.wastes_science().then_some(Unresolved::IdleResearch))
            .collect()
    }

    fn wastes_science(&self) -> bool {
        let empire = &self.actors[self.seat].empire;
        let book = &self.rules.book;
        empire.research.queue.is_empty()
            && book.technologies().any(|id| !empire.effects.has(id))
            && empire
                .cities
                .iter()
                .zip(self.connections())
                .any(|(city, connection)| {
                    let connected = connection.pays();
                    let next = self.round + 1;
                    let account = city.account(&self.rules, &empire.effects, connected, next);
                    account.full_output.science > Quantity::ZERO
                })
    }
}

impl Actor {
    fn city(&self, id: CityId) -> Result<&City, Refusal> {
        self.empire
            .cities
            .iter()
            .find(|city| city.id == id)
            .ok_or(Refusal::NoSuchCity(id))
    }

    fn found_city(&mut self, id: UnitId, naming: &Naming) -> Result<(CityId, Hex), Refusal> {
        let units = &mut self.exploration.view.units;
        let index = units
            .iter()
            .position(|unit| unit.id == id && unit.kind == UnitKind::Settler)
            .ok_or(Refusal::NoSuchSettler(id))?;
        let at = units[index].at;
        if self.exploration.view.blocked_sites.contains(&at) {
            return Err(Refusal::TooClose);
        }
        units.remove(index);
        let city = CityId(self.empire.cities.len() as u32 + 1);
        self.empire.cities.push(City::new(
            city,
            naming.city(city),
            at,
            &self.exploration.view,
            &self.empire.cities,
        ));
        Ok((city, at))
    }

    fn set_production(
        &mut self,
        id: CityId,
        queue: &[String],
        book: &Rulebook,
        resources: &Stocks,
    ) -> Result<Vec<Event>, Refusal> {
        let city = city_mut(&mut self.empire.cities, id)?;
        let effects = &self.empire.effects;
        let population = city.population();
        book.check_queue(queue, id, population, &city.queue, effects, resources)?;
        city.queue = queue.to_vec();
        Ok(vec![Event::ProductionSet {
            city: id,
            queue: city.queue.clone(),
        }])
    }

    fn lock_citizen(&mut self, id: CityId, tile: Hex) -> Result<Vec<Event>, Refusal> {
        let city = city_mut(&mut self.empire.cities, id)?;
        city.lock(tile, self.exploration.view.size)?;
        Ok(vec![Event::CitizenLocked { city: id, tile }])
    }

    fn release_citizen(&mut self, id: CityId, tile: Hex) -> Result<Vec<Event>, Refusal> {
        city_mut(&mut self.empire.cities, id)?.release(tile)?;
        Ok(vec![Event::CitizenReleased { city: id, tile }])
    }

    fn buy_tile(&mut self, id: CityId, tile: Hex) -> Result<Vec<Event>, Refusal> {
        let city = self.city(id)?;
        let borders = city.can_claim(tile, &self.exploration.view, &self.empire.cities);
        let cost = check_purchase(tile, borders, city.purchase_cost(), self.empire.gold)?;
        city_mut(&mut self.empire.cities, id)?.claim(tile);
        self.empire.gold = self.empire.gold - cost;
        Ok(vec![Event::TileBought {
            city: id,
            tile,
            cost,
        }])
    }

    fn invest(
        &mut self,
        id: CityId,
        building: &str,
        book: &Rulebook,
    ) -> Result<Vec<Event>, Refusal> {
        let city = city_mut(&mut self.empire.cities, id)?;
        let (saved, cost) = book.invest(building, &city.works(), self.empire.gold)?;
        city.invest(building.to_owned(), saved);
        self.empire.gold = self.empire.gold - cost;
        Ok(vec![Event::Invested {
            city: id,
            building: building.to_owned(),
            cost,
            saved,
        }])
    }
}

fn city_mut(cities: &mut [City], id: CityId) -> Result<&mut City, Refusal> {
    cities
        .iter_mut()
        .find(|city| city.id == id)
        .ok_or(Refusal::NoSuchCity(id))
}

impl Empire {
    fn upkeep(&self, rules: &Rules, units: usize) -> Upkeep {
        if self.cities.is_empty() {
            return Upkeep::default();
        }
        let roads = self.cities.iter().flat_map(|city| {
            let land = city.territory.iter().filter(|&&at| at != city.at);
            land.filter(|&&at| rules.tile(at).has_road())
        });
        rules.book.upkeep(units, roads.count())
    }

    fn stocks(&self, rules: &Rules, units: &[Unit], connections: &[Connection]) -> Vec<Stocks> {
        let cities = self.cities.iter().zip(connections);
        let holders = cities.map(|(city, connection)| Holder {
            city: city.id,
            at: city.at,
            territory: &city.territory,
            queue: &city.queue,
            connection,
        });
        rules.book.stocks(
            &self.effects,
            &holders.collect::<Vec<_>>(),
            units,
            &self.civilians.pending,
            |at| Some(rules.tile(at)),
        )
    }

    fn settle(
        &mut self,
        rules: &Rules,
        view: &MapView,
        round: u32,
        discoveries: &Discoveries,
        connections: Vec<Connection>,
        census: Option<&Census>,
    ) -> Settlement {
        let mut resources = self.stocks(rules, &view.units, &connections);
        let (accounts, happiness) = accounts(
            rules,
            &self.effects,
            &self.cities,
            &connections,
            &resources,
            round,
            census,
        );
        let discontent = happiness.map(|it| rules.book.discontent(it.score));
        let discontent = discontent.unwrap_or_default();
        let income = accounts.iter().fold(Quantity::ZERO, |sum, account| {
            sum + account.ledger.total.gold
        });
        let gold_before = self.gold;
        let upkeep = self.upkeep(rules, view.units.len());
        let effects = &mut self.effects;
        let (payment, gold) = Payment::settle(
            gold_before,
            income,
            upkeep,
            effects,
            &rules.book,
            &view.units,
        );
        self.gold = gold;
        let mut units = view.units.clone();
        if let Some(gone) = payment.disbanded {
            units.retain(|unit| unit.id != gone.id);
            self.civilians.projects.remove(&gone.id);
            resources = self.stocks(rules, &units, &connections);
        }
        let mut science = Quantity::ZERO;
        let mut cities = Vec::with_capacity(self.cities.len());
        let accounts = accounts.into_iter().zip(connections).zip(resources);
        for (index, ((account, connection), resources)) in accounts.enumerate() {
            let made = account.ledger.total;
            science = science + made.science;
            let claim = self.cities[index].next_claim(made.culture, rules, view, &self.cities);
            let city = &mut self.cities[index];
            let report = city.settle(connection, account, rules, claim, resources, discontent);
            if let Some(id) = &report.completed {
                match rules.book.product(id).map(|product| product.kind) {
                    Some(ProductKind::Unit(unit)) => {
                        let content = &rules.book.content;
                        self.civilians.enqueue_trained(city, unit, content);
                    }
                    _ => {
                        let grants = self
                            .effects
                            .acquire(&rules.book.content, id, Some(city.id), round)
                            .expect("validated building");
                        self.civilians.enqueue_workers(city.at, grants);
                    }
                }
            }
            cities.push(report);
        }
        let research = self
            .research
            .settle(&rules.book, cities.len(), science, discoveries);
        for id in &research.completed {
            let grants = self
                .effects
                .acquire(&rules.book.content, id, None, round)
                .expect("validated technology");
            self.civilians.enqueue_workers(self.cities[0].at, grants);
        }
        let age = self.meter.settle(
            &rules.book,
            &mut self.effects,
            happiness.as_ref(),
            cities.len(),
            round,
        );
        if let Some(age) = age.as_ref().filter(|age| age.workers > 0) {
            let capital = self.cities[0].at;
            self.civilians.enqueue_workers(capital, age.workers);
        }
        self.celebrate(&rules.book, view, round, &mut cities);
        let improved = self.civilians.advance_projects();
        let spawned = self.civilians.deliver(view);
        let workers = units.iter().chain(&spawned);
        let workers = workers.filter(|unit| unit.kind == UnitKind::Worker);
        let workers = workers.count() as u32;
        Settlement {
            actor: view.actor,
            round,
            gold_added: self.gold - gold_before,
            gold: self.gold,
            payment: Box::new(payment),
            happiness: happiness.map(Box::new),
            golden_age: age.map(|age| Box::new(age.report)),
            workers,
            research,
            spawned,
            improved,
            cities,
        }
    }

    fn celebrate(
        &mut self,
        book: &Rulebook,
        view: &MapView,
        round: u32,
        reports: &mut [CityReport],
    ) {
        let Some(wishes) = book.wishes().filter(|_| !book.is_city_state(&self.effects)) else {
            return;
        };
        let deposits = OnceCell::new();
        for (index, report) in reports.iter_mut().enumerate() {
            let others = self.cities.iter().filter(|city| city.id != report.city);
            let wanted = others.filter_map(|city| city.festivity.wish);
            let asked_elsewhere = wanted.map(|wish| wish.luxury).collect();
            let city = &mut self.cities[index];
            let townsfolk = Townsfolk {
                at: city.at,
                population: city.population(),
                receives: book.luxuries(&report.resources).collect(),
                asked_elsewhere: &asked_elsewhere,
            };
            let known = || deposits.get_or_init(|| Deposits::on(view, book));
            let resolved = city.festivity.settle(wishes, &townsfolk, round, known);
            report.asks_for = resolved.asks_for;
            report.celebrates = resolved.celebrates;
        }
    }
}
