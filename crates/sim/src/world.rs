mod checkpoint;

pub use checkpoint::{Checkpoint, fingerprint};

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::city::{CITY_SPACING, City, CityId, CityReport, CityView, WORK_RADIUS, check_purchase};
use crate::civilian::Civilians;
use crate::definition::{InvalidDefinition, Rules, UnitId, WorldDefinition};
use crate::exploration::{Exploration, MapView, Observation, UnitKind};
use crate::hex::Hex;
use crate::naming::Naming;
use crate::passage::{Links, SeenLink, connections};
use crate::research::{Discoveries, Research};
use crate::resource::Holder;
use crate::{
    ActorId, Connection, Content, Effects, Improved, Improvement, KnownLink, Ledger, LinkCondition,
    LinkId, PassageRight, ProductKind, Project, Quantity, ResearchReport, Resource, Rulebook,
    Stocks, Unit, UnitDefinition,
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
    SetLink {
        link: LinkId,
        condition: LinkCondition,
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
    CitizenReleased {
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
    PassageGranted(PassageRight),
    PassageWithdrawn {
        link: LinkId,
        empire: ActorId,
    },
    LinkSet {
        link: LinkId,
        condition: LinkCondition,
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
    NotAdjacent {
        from: Hex,
        to: Hex,
    },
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
    TooFarToWork {
        tile: Hex,
        distance: u32,
    },
    AlreadyLocked(Hex),
    NotLocked(Hex),
    TooClose,
    TooSmall,
    NoResource(Resource),
    NotWorkable(Hex),
    NotOnBorder(Hex),
    InsufficientGold,
    Locked(String),
    InvalidResearch(String),
    NotWorker(UnitId),
    AlreadyImproved(Hex),
    NoSuchImprovement(Improvement),
    WrongTerrain(Hex),
    YieldLimit(Hex),
    NoSuchLink(LinkId),
    NotController(LinkId),
    NotMet(ActorId),
    NoPassage {
        link: LinkId,
        empire: ActorId,
    },
    RoundBegan(u32),
    LinkOutOfSight(LinkId),
    LinkIs {
        link: LinkId,
        condition: LinkCondition,
    },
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
            Refusal::InsufficientGold => write!(formatter, "not enough gold to buy this tile"),
            Refusal::Locked(id) => write!(formatter, "research {id:?} first"),
            Refusal::InvalidResearch(problem) => formatter.write_str(problem),
            Refusal::NotWorker(UnitId(id)) => write!(formatter, "unit {id} is not a worker"),
            Refusal::AlreadyImproved(at) => write!(formatter, "{at} is already improved"),
            Refusal::NoSuchImprovement(improvement) => {
                write!(formatter, "there is no improvement {:?}", improvement.id())
            }
            Refusal::WrongTerrain(at) => write!(formatter, "unsuitable terrain at {at}"),
            Refusal::YieldLimit(at) => write!(formatter, "improvement exceeds yield limit at {at}"),
            Refusal::NoSuchLink(LinkId(id)) => write!(formatter, "you know of no link {id:?}"),
            Refusal::NotController(LinkId(id)) => {
                write!(formatter, "you do not control link {id:?}")
            }
            Refusal::NotMet(ActorId(id)) => write!(formatter, "you have not met empire {id}"),
            Refusal::NoPassage {
                link: LinkId(id),
                empire: ActorId(empire),
            } => write!(formatter, "empire {empire} has no passage over link {id:?}"),
            Refusal::RoundBegan(round) => write!(formatter, "round {round} has already begun"),
            Refusal::LinkOutOfSight(LinkId(id)) => {
                write!(formatter, "link {id:?} is out of sight")
            }
            Refusal::LinkIs {
                link: LinkId(id),
                condition,
            } => write!(formatter, "link {id:?} is {condition}"),
        }
    }
}

impl std::error::Error for Refusal {}

#[derive(Clone, Debug)]
pub struct World {
    rules: Rules,
    naming: Vec<Naming>,
    round: u32,
    seat: usize,
    actors: Vec<Actor>,
    links: Links,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Position<'a> {
    round: u32,
    seat: usize,
    actors: Cow<'a, [Actor]>,
    improvements: Vec<Improved>,
    #[serde(default, skip_serializing_if = "Links::is_empty")]
    links: Cow<'a, Links>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Actor {
    empire: Empire,
    exploration: Exploration,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Empire {
    gold: Quantity,
    effects: Effects,
    cities: Vec<City>,
    research: Research,
    civilians: Civilians,
}

struct ConnectedCity<'a> {
    city: &'a City,
    connection: Connection,
    resources: Stocks,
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
                let new = City::new(id, naming.city(id), city.at, &exploration.view, &cities);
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
                    research: Research::default(),
                    civilians,
                },
                exploration,
            });
        }
        let mut world = World {
            links: Links::new(&rules, &definition.passage_rights),
            rules,
            naming,
            round: 1,
            seat: 0,
            actors,
        };
        for seat in 0..world.actors.len() {
            world.seat = seat;
            world.look_around();
            let actor = &mut world.actors[seat];
            let spawned = actor.empire.civilians.deliver(&actor.exploration.view);
            if !spawned.is_empty() {
                actor.exploration.view.units.extend(spawned);
                world.look_around();
            }
        }
        world.seat = 0;
        world.reveal();
        Ok(world)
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
            links: Cow::Borrowed(&self.links),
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
        let is_seat = |actor| definition.seats().any(|seat| seat == actor);
        position.links.validate(&rules, is_seat)?;
        for actor in &actors {
            for (id, seen) in &actor.exploration.links {
                if !rules.links.contains_key(id) || !(1..=position.round).contains(&seen.last_seen)
                {
                    return Err(format!("invalid saved knowledge of link {:?}", id.0));
                }
            }
        }
        for change in position.improvements {
            let invalid =
                |problem| format!("invalid saved improvement at {}: {problem}", change.at);
            if !rules.size.contains(change.at) {
                return Err(invalid(Refusal::OffTheMap(change.at)));
            }
            rules.improve(change).map_err(invalid)?;
        }
        let mut stacks = BTreeMap::<Hex, Vec<(ActorId, UnitKind)>>::new();
        let mut owned = BTreeSet::new();
        let mut names = BTreeSet::new();
        for actor in &mut actors {
            let empire = &actor.empire;
            let map = &actor.exploration.view;
            empire.effects.validate(&rules.book.content)?;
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
            for seen in map.tiles.values() {
                rules
                    .book
                    .check_improvement(&seen.tile)
                    .map_err(|e| format!("invalid saved memory of {}: {e}", seen.tile.at))?;
                if seen.tile.resource != rules.tile(seen.tile.at).resource {
                    return Err(format!(
                        "invalid saved memory of {}: wrong resource",
                        seen.tile.at
                    ));
                }
            }
            for (index, city) in empire.cities.iter().enumerate() {
                if city.id.0 as usize != index + 1 || !city.territory.contains(&city.at) {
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
            }
            actor.exploration.update_sight(&rules, &empire.cities);
        }
        let mut world = Self {
            rules,
            naming,
            round: position.round,
            seat: position.seat,
            actors,
            links: position.links.into_owned(),
        };
        world.reveal();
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
        self.look_around();
        self.learn_links();
    }

    fn look_around(&mut self) {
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
    }

    fn learn_links(&mut self) {
        let round = self.round;
        let exploration = &mut self.actors[self.seat].exploration;
        let (view, known) = (&exploration.view, &mut exploration.links);
        for (id, link) in &self.rules.links {
            let condition = self.links.conditions[id];
            let planned = condition == LinkCondition::Unbuilt && link.controller.is_some();
            let in_sight = !planned && link.ends.iter().any(|end| view.visible.contains(end));
            if in_sight
                || link.controller == Some(view.actor)
                || self.links.has_right(id, view.actor, round)
            {
                let last_seen = round;
                known.insert(
                    id.clone(),
                    SeenLink {
                        condition,
                        last_seen,
                    },
                );
            }
        }
        while self.finds_a_used_link_changed() {}
    }

    fn finds_a_used_link_changed(&mut self) -> bool {
        let last_seen = self.round;
        let connections = self.connections(self.round);
        let known = &mut self.actors[self.seat].exploration.links;
        let mut changed = false;
        for id in connections.iter().flat_map(Connection::links) {
            let condition = self.links.conditions[id];
            let seen = SeenLink {
                condition,
                last_seen,
            };
            let before = known.insert(id.clone(), seen);
            changed |= before.is_some_and(|before| before.condition != condition);
        }
        changed
    }

    fn known_links(&self, rights_in_round: u32) -> Vec<KnownLink> {
        let exploration = &self.actors[self.seat].exploration;
        self.links.known(exploration, &self.rules, rights_in_round)
    }

    fn connections(&self, rights_in_round: u32) -> Vec<Connection> {
        let cities = self.actors[self.seat].empire.cities.iter();
        let places = cities.map(|city| (city.at, city.population()));
        connections(&self.known_links(rights_in_round), self.round, places)
    }

    fn discoveries(&self) -> Discoveries {
        let met = &self.actors[self.seat].exploration.met;
        self.actors
            .iter()
            .filter_map(|actor| {
                let id = actor.exploration.view.actor;
                if !met.contains(&id) {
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

    fn civilizations(&self) -> BTreeMap<ActorId, String> {
        let own = &self.actors[self.seat].exploration;
        self.actors
            .iter()
            .zip(&self.naming)
            .map(|(actor, naming)| (actor.exploration.view.actor, naming))
            .filter(|(id, _)| *id == own.view.actor || own.met.contains(id))
            .map(|(id, naming)| (id, naming.civilization.clone()))
            .collect()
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
            Order::Move { unit, path } => Ok(vec![self.move_unit(*unit, path, step)?]),
            Order::FoundCity { settler } => {
                let events = actor.found_city(*settler, &self.naming[self.seat])?;
                self.reveal();
                Ok(events)
            }
            Order::SetProduction { city, queue } => {
                let resources = self.connected_city(*city)?.resources;
                let actor = &mut self.actors[self.seat];
                actor.set_production(*city, queue, &self.rules.book, &resources)
            }
            Order::LockCitizen { city, tile } => actor.lock_citizen(*city, *tile),
            Order::ReleaseCitizen { city, tile } => actor.release_citizen(*city, *tile),
            Order::BuyTile { city, tile } => actor.buy_tile(*city, *tile),
            Order::Improve {
                worker,
                improvement,
            } => {
                let unit = actor
                    .exploration
                    .view
                    .units
                    .iter_mut()
                    .find(|u| u.id == *worker)
                    .ok_or(Refusal::NoSuchUnit(*worker))?;
                let project = actor.empire.civilians.start(
                    unit,
                    *improvement,
                    &self.rules,
                    &actor.empire.cities,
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
                self.require_control(&right.link)?;
                if !self.met().contains(&right.empire) {
                    return Err(Refusal::NotMet(right.empire));
                }
                if let Some(end) = right.until.filter(|&end| end <= self.round) {
                    return Err(Refusal::RoundBegan(end));
                }
                self.links.grant(right.clone());
                Ok(vec![Event::PassageGranted(right.clone())])
            }
            Order::WithdrawPassage { link, empire } => {
                self.require_control(link)?;
                let (link, empire) = (link.clone(), *empire);
                if !self.links.has_right(&link, empire, self.round) {
                    return Err(Refusal::NoPassage { link, empire });
                }
                self.links.withdraw(&link, empire);
                Ok(vec![Event::PassageWithdrawn { link, empire }])
            }
            Order::SetLink { link, condition } => self.set_link(link, *condition),
            Order::EndTurn => Ok(vec![Event::TurnEnded {
                actor: self.map().actor,
                round: self.round,
                unresolved: self.unresolved_decisions(),
            }]),
        }
    }

    fn controller(&self, link: &LinkId) -> Result<Option<ActorId>, Refusal> {
        let known = &self.actors[self.seat].exploration.links;
        if !known.contains_key(link) {
            return Err(Refusal::NoSuchLink(link.clone()));
        }
        Ok(self.rules.links[link].controller)
    }

    fn require_control(&self, link: &LinkId) -> Result<(), Refusal> {
        if self.controller(link)? != Some(self.map().actor) {
            return Err(Refusal::NotController(link.clone()));
        }
        Ok(())
    }

    fn set_link(&mut self, id: &LinkId, next: LinkCondition) -> Result<Vec<Event>, Refusal> {
        if self.controller(id)?.is_some() {
            self.require_control(id)?;
        }
        let link = id.clone();
        let known = &mut self.actors[self.seat].exploration.links;
        let SeenLink {
            condition,
            last_seen,
        } = known[id];
        if last_seen < self.round {
            return Err(Refusal::LinkOutOfSight(link));
        }
        if !condition.can_become(next) {
            return Err(Refusal::LinkIs { link, condition });
        }
        let condition = next;
        known.insert(
            id.clone(),
            SeenLink {
                condition,
                last_seen,
            },
        );
        self.links.conditions.insert(id.clone(), condition);
        self.learn_links();
        Ok(vec![Event::LinkSet { link, condition }])
    }

    pub fn capital(&self) -> Option<Hex> {
        let cities = &self.actors[self.seat].empire.cities;
        cities.first().map(|city| city.at)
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
        let empire = &self.actors[self.seat].empire;
        let discoveries = self.discoveries();
        let connections = self.connections(self.round);
        let resources = empire.stocks(&self.rules, self.map(), &connections);
        let cities: Vec<_> = empire
            .cities
            .iter()
            .zip(connections)
            .zip(resources)
            .map(|((city, connection), resources)| {
                city.view(
                    &self.rules,
                    &empire.effects,
                    connection,
                    resources,
                    self.round,
                )
            })
            .collect();
        let science = cities
            .iter()
            .fold(Quantity::ZERO, |sum, city| sum + city.output.science);
        Observation {
            round: self.round,
            gold: empire.gold,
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
            civilizations: self.civilizations(),
            projects: empire.civilians.projects.values().copied().collect(),
            pending: empire.civilians.pending.clone(),
            cities,
            links: self.known_links(self.round),
            passage_rights: self
                .links
                .rights_concerning(self.map().actor, &self.rules, self.round),
            map: self.map().clone(),
        }
    }

    pub fn effects(&self) -> &Effects {
        &self.actors[self.seat].empire.effects
    }

    fn connected_city(&self, id: CityId) -> Result<ConnectedCity<'_>, Refusal> {
        let empire = &self.actors[self.seat].empire;
        let mut connections = self.connections(self.round);
        let mut resources = empire.stocks(&self.rules, self.map(), &connections);
        let index = empire.cities.iter().position(|city| city.id == id);
        let index = index.ok_or(Refusal::NoSuchCity(id))?;
        Ok(ConnectedCity {
            city: &empire.cities[index],
            connection: connections.swap_remove(index),
            resources: resources.swap_remove(index),
        })
    }

    pub fn inspect_city(&self, id: CityId) -> Result<CityView, Refusal> {
        let ConnectedCity {
            city,
            connection,
            resources,
        } = self.connected_city(id)?;
        Ok(city.view(
            &self.rules,
            self.effects(),
            connection,
            resources,
            self.round,
        ))
    }

    pub fn explain_city(&self, id: CityId) -> Result<Ledger, Refusal> {
        let ConnectedCity {
            city, connection, ..
        } = self.connected_city(id)?;
        Ok(city
            .output(&self.rules, self.effects(), &connection, self.round)
            .0)
    }

    pub fn preview_settlement(&self) -> Settlement {
        self.actors[self.seat].empire.clone().settle(
            &self.rules,
            self.map(),
            self.round + 1,
            &self.discoveries(),
            self.connections(self.round + 1),
        )
    }

    pub fn begin_turn(&mut self, seat: usize, round: u32) -> Settlement {
        self.seat = seat;
        self.round = round;
        self.reveal();
        let discoveries = self.discoveries();
        let connections = self.connections(round);
        let actor = &mut self.actors[seat];
        let settlement = actor.empire.settle(
            &self.rules,
            &actor.exploration.view,
            round,
            &discoveries,
            connections,
        );
        for &change in &settlement.improved {
            self.rules
                .improve(change)
                .expect("checked when the work began");
        }
        actor
            .exploration
            .view
            .units
            .extend_from_slice(&settlement.spawned);
        actor.exploration.refresh(&actor.empire.civilians.projects);
        if !settlement.spawned.is_empty() || !settlement.improved.is_empty() {
            self.reveal();
        }
        settlement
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
                .zip(self.connections(self.round))
                .any(|(city, connection)| {
                    let (ledger, _) =
                        city.output(&self.rules, &empire.effects, &connection, self.round);
                    ledger.total.science > Quantity::ZERO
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

    fn found_city(&mut self, id: UnitId, naming: &Naming) -> Result<Vec<Event>, Refusal> {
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
        Ok(vec![Event::CityFounded { city, at }])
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
}

fn city_mut(cities: &mut [City], id: CityId) -> Result<&mut City, Refusal> {
    cities
        .iter_mut()
        .find(|city| city.id == id)
        .ok_or(Refusal::NoSuchCity(id))
}

impl Empire {
    fn stocks(&self, rules: &Rules, view: &MapView, connections: &[Connection]) -> Vec<Stocks> {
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
            &view.units,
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
    ) -> Settlement {
        let ledgers: Vec<_> = self
            .cities
            .iter()
            .zip(&connections)
            .map(|(city, connection)| city.output(rules, &self.effects, connection, round).0)
            .collect();
        let gold_added = ledgers
            .iter()
            .fold(Quantity::ZERO, |sum, ledger| sum + ledger.total.gold);
        self.gold = self.gold + gold_added;
        let mut science = Quantity::ZERO;
        let mut cities = Vec::with_capacity(self.cities.len());
        let resources = self.stocks(rules, view, &connections);
        let accounts = ledgers.into_iter().zip(connections).zip(resources);
        for (index, ((ledger, connection), resources)) in accounts.enumerate() {
            science = science + ledger.total.science;
            let claim =
                self.cities[index].next_claim(ledger.total.culture, rules, view, &self.cities);
            let city = &mut self.cities[index];
            let report = city.settle(connection, ledger, rules, claim, resources);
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
        let improved = self.civilians.advance_projects();
        let spawned = self.civilians.deliver(view);
        let workers = view.workers()
            + spawned
                .iter()
                .filter(|unit| unit.kind == UnitKind::Worker)
                .count() as u32;
        Settlement {
            actor: view.actor,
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
