use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use sim::{
    ActorId, Blocked, CityId, CityReport, Event, Hex, Improvement, MapView, Order,
    PopulationChange, Quantity, Refusal, Settlement, Unit, UnitId, UnitKind, World,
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
    contacts: BTreeSet<(ActorId, UnitId)>,
}

impl Session {
    pub fn notices(&self) -> &[Notice] {
        &self.journal.entries
    }
}

impl Journal {
    pub(crate) fn new(world: &World) -> Self {
        let mut journal = Self::default();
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
            contacts: map.contacts.iter().map(|u| (u.owner, u.id)).collect(),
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
                    Event::CityFounded { city, at } => {
                        self.push(round, at, News::Founded(city));
                        self.sightings(world.map(), round);
                    }
                    Event::TileBought { city, tile, cost } => {
                        self.push(round, tile, News::Bought { city, cost });
                        self.sightings(world.map(), round);
                    }
                    _ => {}
                }
            }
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
            for id in &accounts.research.completed {
                self.push(round, at, News::Discovered(id.clone()));
            }
            for report in &accounts.cities {
                self.settled(round, report);
            }
            for &Unit { id, kind, at, .. } in &accounts.spawned {
                self.push(round, at, News::Ready { unit: id, kind });
            }
            for change in &accounts.improved {
                self.push(round, change.at, News::Improved(change.improvement));
            }
        }
        for delivery in world.pending() {
            self.push(round, delivery.at, News::NoRoom(delivery.kind));
        }
        self.sightings(map, round);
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
