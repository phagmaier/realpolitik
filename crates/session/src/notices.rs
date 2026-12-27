use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use sim::{
    ActorId, AgeReport, BALANCED_SCORE, Bill, Blocked, CityId, CityReport, Connection, Event, Hex,
    Improvement, LinkId, MapView, NaturalWonder, Order, Payment, PopulationChange, Quantity,
    Refusal, Resource, Settlement, Unit, UnitId, UnitKind, World,
};

use crate::Session;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Notice {
    pub round: u32,
    pub at: Hex,
    pub kind: News,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum News {
    Turn,
    Founded(CityId),
    Bought {
        city: CityId,
        cost: Quantity,
    },
    Hired {
        city: CityId,
        kind: UnitKind,
        cost: Quantity,
    },
    Invested {
        city: CityId,
        building: String,
        cost: Quantity,
    },
    Closed {
        city: CityId,
        building: String,
    },
    Reopened {
        city: CityId,
        building: String,
    },
    Disbanded {
        unit: UnitId,
        kind: UnitKind,
    },
    Grew {
        city: CityId,
        population: u32,
    },
    Starved {
        city: CityId,
        population: u32,
    },
    Completed {
        city: CityId,
        product: String,
    },
    Claimed(CityId),
    LostProduction {
        city: CityId,
        lost: Quantity,
        blocked: Option<Blocked>,
    },
    Discovered(String),
    Ready {
        unit: UnitId,
        kind: UnitKind,
    },
    Improved(Improvement),
    CutOff {
        city: CityId,
        closed_by: Option<ActorId>,
    },
    Connected(CityId),
    NoRoom(UnitKind),
    Halted {
        unit: UnitId,
        kind: UnitKind,
        reason: Refusal,
    },
    Met {
        owner: ActorId,
        unit: Option<UnitKind>,
    },
    FoundCity {
        owner: ActorId,
        name: String,
    },
    Sighted {
        owner: ActorId,
        kind: UnitKind,
    },
    Mood(u32),
    GoldenAge {
        turns: u32,
    },
    GoldenAgeEnded,
    AsksFor {
        city: CityId,
        luxury: Resource,
    },
    Celebrates {
        city: CityId,
        luxury: Resource,
        turns: u32,
    },
    SearchedRuins(String),
    SawWonder(NaturalWonder),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Travel {
    pub owner: ActorId,
    pub unit: UnitId,
    pub kind: UnitKind,
    pub path: Vec<Hex>,
}

#[derive(Default)]
pub(crate) struct Journal {
    entries: Vec<Notice>,
    met: BTreeSet<ActorId>,
    cities: BTreeSet<Hex>,
    wonders: BTreeSet<NaturalWonder>,
    contacts: BTreeSet<(ActorId, UnitId)>,
    routes: BTreeMap<CityId, Steps>,
}

type Steps = Vec<(Hex, Hex)>;

fn routes_in_use(world: &World) -> BTreeMap<CityId, Steps> {
    let routes: Vec<_> = world
        .city_connections()
        .filter_map(|(city, _, connection)| match connection {
            Connection::Connected(route) if connection.pays() => Some((city, &route.links)),
            _ => None,
        })
        .collect();
    let used: BTreeSet<_> = routes.iter().flat_map(|(_, links)| *links).collect();
    let links = world.links().iter().map(|known| &known.link);
    let links: BTreeMap<_, _> = links
        .filter(|link| used.contains(&link.id))
        .map(|link| (link.id, link))
        .collect();
    let steps_over = |ids: &[LinkId]| {
        let links = ids.iter().filter_map(|id| links.get(id));
        links.flat_map(|link| link.steps()).collect()
    };
    let routes = routes.into_iter();
    routes.map(|(city, ids)| (city, steps_over(ids))).collect()
}

fn who_closed(route: &[(Hex, Hex)], world: &World) -> Option<ActorId> {
    let closed = world.links().iter().filter(|known| !known.permitted);
    let closed: BTreeMap<_, _> = closed
        .flat_map(|known| known.link.steps().map(|step| (step, known.link.controller)))
        .collect();
    route.iter().find_map(|step| *closed.get(step)?)
}

fn center_of(world: &World, city: CityId) -> Hex {
    world.center_of(city).expect("the empire's own city")
}

impl Session {
    pub fn notices(&self) -> &[Notice] {
        &self.journal.entries
    }
}

impl Journal {
    pub(crate) fn new(world: &World) -> Self {
        let mut journal = Self {
            routes: routes_in_use(world),
            ..Self::default()
        };
        journal.open(world, None);
        journal
    }

    pub(crate) fn restore(world: &World, entries: Vec<Notice>) -> Result<Self, String> {
        let map = world.map();
        let mut round = 0;
        for (index, entry) in entries.iter().enumerate() {
            if entry.round == 0
                || entry.round < round
                || (entry.round != round) != (entry.kind == News::Turn)
                || !map.size.contains(entry.at)
            {
                return Err(format!(
                    "invalid round or location in saved notices[{index}]"
                ));
            }
            round = entry.round;
        }
        if round != world.round() {
            return Err("saved notices do not reach the current turn".into());
        }
        Ok(Self {
            entries,
            met: world.met().clone(),
            cities: map
                .tiles
                .iter()
                .filter_map(|(&at, seen)| seen.foreign_city.as_ref().map(|_| at))
                .collect(),
            wonders: map
                .tiles
                .values()
                .filter_map(|seen| seen.tile.wonder)
                .collect(),
            contacts: map.contacts.iter().map(|u| (u.owner, u.id)).collect(),
            routes: routes_in_use(world),
        })
    }

    pub(crate) fn push(&mut self, round: u32, at: Hex, kind: News) {
        self.entries.push(Notice { round, at, kind });
    }

    pub(crate) fn apply(
        &mut self,
        world: &mut World,
        order: &Order,
        travel: &mut Vec<Travel>,
    ) -> Result<Vec<Event>, Refusal> {
        let round = world.round();
        let owner = world.map().actor;
        let mut continuing = false;
        let events = world.apply_with_steps(order, |world, from, unit| {
            if world.seat() == 0 {
                self.sightings(world.map(), round);
            } else {
                if !world.visible_to(0, unit.at) {
                    self.contacts.remove(&(owner, unit.id));
                    continuing = false;
                    return;
                }
                self.contact(round, owner, unit.id, unit.kind, unit.at);
                if !world.visible_to(0, from) {
                    return;
                }
            }
            if !continuing {
                let mut path =
                    Vec::with_capacity(usize::from(unit.kind.allowance().most_steps()) + 1);
                path.push(from);
                travel.push(Travel {
                    owner,
                    unit: unit.id,
                    kind: unit.kind,
                    path,
                });
                continuing = true;
            }
            travel.last_mut().unwrap().path.push(unit.at);
        })?;
        if world.seat() == 0 {
            for event in &events {
                match *event {
                    Event::SearchedRuins { at, ref find, .. } => {
                        self.push(round, at, News::SearchedRuins(find.clone()));
                    }
                    Event::CityFounded { city, at } => {
                        self.push(round, at, News::Founded(city));
                        self.sightings(world.map(), round);
                    }
                    Event::TileBought { city, tile, cost } => {
                        self.push(round, tile, News::Bought { city, cost });
                        self.sightings(world.map(), round);
                    }
                    Event::UnitBought { city, unit, cost } => {
                        let kind = unit.kind;
                        self.push(round, unit.at, News::Hired { city, kind, cost });
                        self.sightings(world.map(), round);
                    }
                    Event::Invested {
                        city,
                        ref building,
                        cost,
                        ..
                    } => {
                        let at = center_of(world, city);
                        let building = building.clone();
                        let news = News::Invested {
                            city,
                            building,
                            cost,
                        };
                        self.push(round, at, news);
                    }
                    _ => {}
                }
            }
            self.compare_connections(world);
        }
        Ok(events)
    }

    pub(crate) fn open(&mut self, world: &World, accounts: Option<&Settlement>) {
        let round = world.round();
        let map = world.map();
        if world.seat() != 0 {
            if let Some(accounts) = accounts {
                for &Unit { id, kind, at, .. } in &accounts.spawned {
                    if world.visible_to(0, at) {
                        self.contact(round, map.actor, id, kind, at);
                    }
                }
            }
            return;
        }
        let at = world.capital().unwrap_or_else(|| map.units[0].at);
        self.push(round, at, News::Turn);
        if let Some(accounts) = accounts {
            self.paid(world, round, &accounts.payment);
            self.mood(
                world,
                round,
                at,
                accounts.happiness.as_ref().map(|it| it.score),
            );
            if let Some(age) = &accounts.golden_age {
                self.golden_age(round, at, age);
            }
            for id in &accounts.research.completed {
                self.push(round, at, News::Discovered(id.clone()));
            }
            let celebration = world.rulebook().rounds_in_a_celebration();
            for report in &accounts.cities {
                self.settled(round, report);
                self.festivities(round, report, celebration.unwrap_or_default());
                self.connection(world, report.city, report.at, report.connection.pays());
            }
            for &Unit { id, kind, at, .. } in &accounts.spawned {
                self.push(round, at, News::Ready { unit: id, kind });
            }
            for change in &accounts.improved {
                self.push(round, change.at, News::Improved(change.improvement));
            }
        }
        self.compare_connections(world);
        for delivery in world.pending() {
            self.push(round, delivery.at, News::NoRoom(delivery.kind));
        }
        self.sightings(map, round);
    }

    fn paid(&mut self, world: &World, round: u32, payment: &Payment) {
        for &Bill {
            city, ref building, ..
        } in &payment.closed
        {
            let building = building.clone();
            self.push(
                round,
                center_of(world, city),
                News::Closed { city, building },
            );
        }
        for &Bill {
            city, ref building, ..
        } in &payment.reopened
        {
            let building = building.clone();
            self.push(
                round,
                center_of(world, city),
                News::Reopened { city, building },
            );
        }
        if let Some(Unit { id, kind, at, .. }) = payment.disbanded {
            self.push(round, at, News::Disbanded { unit: id, kind });
        }
    }

    fn mood(&mut self, world: &World, round: u32, at: Hex, score: Option<u32>) {
        let Some(score) = score else {
            return;
        };
        let consequences = |score| {
            let discontent = world.rulebook().discontent(score);
            (discontent.slowdown > 0, discontent.yield_loss > 0)
        };
        let earlier = self
            .entries
            .iter()
            .rev()
            .find_map(|entry| match entry.kind {
                News::Mood(score) => Some(score),
                _ => None,
            });
        if consequences(earlier.unwrap_or(BALANCED_SCORE)) != consequences(score) {
            self.push(round, at, News::Mood(score));
        }
    }

    fn golden_age(&mut self, round: u32, at: Hex, age: &AgeReport) {
        if age.began {
            let turns = age.turns_left;
            self.push(round, at, News::GoldenAge { turns });
        } else if age.ended {
            self.push(round, at, News::GoldenAgeEnded);
        }
    }

    fn festivities(&mut self, round: u32, report: &CityReport, turns: u32) {
        let CityReport { city, at, .. } = *report;
        if let Some(luxury) = report.celebrates {
            let news = News::Celebrates {
                city,
                luxury,
                turns,
            };
            self.push(round, at, news);
        }
        if let Some(luxury) = report.asks_for {
            self.push(round, at, News::AsksFor { city, luxury });
        }
    }

    fn settled(&mut self, round: u32, report: &CityReport) {
        let city = report.city;
        let at = report.at;
        if let Some(change) = report.population_change {
            let kind = match change {
                PopulationChange::Grew(population) => News::Grew { city, population },
                PopulationChange::Starved(population) => News::Starved { city, population },
            };
            self.push(round, at, kind);
        }
        if let Some(product) = &report.completed {
            self.push(
                round,
                at,
                News::Completed {
                    city,
                    product: product.clone(),
                },
            );
        }
        if let Some(tile) = report.claimed {
            self.push(round, tile, News::Claimed(city));
        }
        if report.production_lost > Quantity::default() {
            self.push(
                round,
                at,
                News::LostProduction {
                    city,
                    lost: report.production_lost,
                    blocked: report.blocked.clone(),
                },
            );
        }
    }

    fn compare_connections(&mut self, world: &World) {
        for (city, at, connection) in world.city_connections() {
            self.connection(world, city, at, connection.pays());
        }
        self.routes = routes_in_use(world);
    }

    fn connection(&mut self, world: &World, city: CityId, at: Hex, is_connected: bool) {
        let news = if is_connected {
            if self.routes.contains_key(&city) {
                return;
            }
            self.routes.insert(city, Steps::new());
            News::Connected(city)
        } else {
            let Some(route) = self.routes.remove(&city) else {
                return;
            };
            News::CutOff {
                city,
                closed_by: who_closed(&route, world),
            }
        };
        self.push(world.round(), at, news);
    }

    fn contact(&mut self, round: u32, owner: ActorId, id: UnitId, kind: UnitKind, at: Hex) {
        if !self.contacts.insert((owner, id)) {
            return;
        }
        let news = if self.met.insert(owner) {
            News::Met {
                owner,
                unit: Some(kind),
            }
        } else {
            News::Sighted { owner, kind }
        };
        self.push(round, at, news);
    }

    fn sightings(&mut self, map: &MapView, round: u32) {
        self.contacts
            .retain(|&(owner, id)| map.contacts.iter().any(|u| (u.owner, u.id) == (owner, id)));
        for unit in &map.contacts {
            self.contact(round, unit.owner, unit.id, unit.kind, unit.at);
        }
        for (&at, seen) in &map.tiles {
            if let Some(wonder) = seen.tile.wonder
                && self.wonders.insert(wonder)
            {
                self.push(round, at, News::SawWonder(wonder));
            }
        }
        let foreign = map.tiles.iter();
        let foreign = foreign.filter_map(|(&at, seen)| Some((at, seen, seen.foreign_owner?)));
        for (at, seen, owner) in foreign {
            if self.met.insert(owner) {
                self.push(round, at, News::Met { owner, unit: None });
            }
            if let Some(name) = &seen.foreign_city
                && self.cities.insert(at)
            {
                self.push(
                    round,
                    at,
                    News::FoundCity {
                        owner,
                        name: name.clone(),
                    },
                );
            }
        }
    }
}
