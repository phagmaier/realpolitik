use std::collections::BTreeSet;

use sim::{
    CITY_SPACING, Hex, Journeys, MapView, Moves, Observation, Order, Rulebook, Unit, UnitId,
    UnitKind, WORK_RADIUS,
};

use crate::outlook::{GOLD, HORIZON, NEW_LUXURY, Outlook, price, worth};
use crate::trace::{Candidate, Decision, Goal, Points, ranked, resume_plan};
use crate::{Memory, Turn};

const EARLY_SIZE: u32 = 2;
const LATER_SIZE: u32 = 5;
const FIRST_CITY_PATIENCE: u32 = 10;
const SITE_LIMIT: usize = 200;
const CITIES_PER_EXTRA_SETTLER: usize = 4;

pub(crate) type Site = Candidate<Hex, 5>;

#[derive(Clone, Copy)]
pub(crate) enum Caution {
    AvoidSuspected,
    AvoidKnown,
}

fn foreign_land(map: &MapView) -> impl Iterator<Item = Hex> {
    map.tiles
        .iter()
        .filter(|(_, seen)| seen.foreign_owner.is_some())
        .map(|(&at, _)| at)
}

fn possible_centers(map: &MapView, owned: &BTreeSet<Hex>) -> Vec<Hex> {
    foreign_land(map)
        .filter(|&at| {
            map.size
                .neighbors(at)
                .all(|near| owned.contains(&near) || !map.tiles.contains_key(&near))
        })
        .collect()
}

fn walking_score(value: Points, turns: u32, patience: u32, bars: Points) -> Points {
    let turns = Points::from(turns);
    let patience = Points::from(patience);
    if value > 0 {
        value * (patience - turns) / patience / (1 + bars)
    } else {
        value * (1 + bars) - turns
    }
}

fn future_settler(from: Hex) -> Unit {
    Unit {
        id: UnitId(u32::MAX),
        kind: UnitKind::Settler,
        at: from,
        movement: Moves::ZERO,
        supplied_by: None,
    }
}

pub fn best_known_site(observation: &Observation, book: &Rulebook, memory: &Memory) -> Option<Hex> {
    let capital = observation.cities.first()?.at;
    let journeys = observation.map.journeys(future_settler(capital));
    let outlook = Outlook { observation, book };
    let none = BTreeSet::new();
    let sites = outlook.sites(&journeys, memory, &none, None, Caution::AvoidSuspected);
    sites.first().map(|site| site.item)
}

pub fn sites_worth_settling(
    observation: &Observation,
    book: &Rulebook,
    journeys: &Journeys,
    reserved: &BTreeSet<Hex>,
) -> Vec<Hex> {
    let outlook = Outlook { observation, book };
    let nothing_learned = Memory::default();
    let caution = Caution::AvoidSuspected;
    let mut sites = outlook.sites(journeys, &nothing_learned, reserved, None, caution);
    sites.retain(|site| observation.bars_founding(site.item).is_none());
    each_a_city_of_its_own(sites)
        .map(|site| site.item)
        .collect()
}

fn each_a_city_of_its_own(sites: Vec<Site>) -> impl Iterator<Item = Site> {
    let mut chosen: Vec<Hex> = Vec::new();
    sites.into_iter().filter(move |site| {
        let mut others = chosen.iter();
        let is_apart = others.all(|other| other.distance(site.item) >= CITY_SPACING);
        if is_apart {
            chosen.push(site.item);
        }
        is_apart
    })
}

impl Outlook<'_> {
    pub(crate) fn sites(
        &self,
        journeys: &Journeys,
        memory: &Memory,
        reserved: &BTreeSet<Hex>,
        standing: Option<Hex>,
        caution: Caution,
    ) -> Vec<Site> {
        let seen = self.observation;
        let owned: BTreeSet<_> = seen
            .cities
            .iter()
            .flat_map(|city| city.territory.iter().copied())
            .chain(foreign_land(&seen.map))
            .collect();
        let centers: Vec<_> = seen
            .cities
            .iter()
            .map(|city| city.at)
            .chain(reserved.iter().copied())
            .chain(match caution {
                Caution::AvoidSuspected => possible_centers(&seen.map, &owned),
                Caution::AvoidKnown => Vec::new(),
            })
            .collect();
        let proven = standing.filter(|at| !seen.map.blocked_sites.contains(at));
        let plausible = |at: &Hex| {
            !owned.contains(at)
                && !memory.barred_sites.contains(at)
                && centers
                    .iter()
                    .all(|center| center.distance(*at) >= CITY_SPACING)
        };
        let first = seen.cities.is_empty();
        let patience = if first {
            FIRST_CITY_PATIENCE
        } else {
            HORIZON as u32
        };
        let mut nearest: Vec<_> = journeys
            .destinations()
            .filter(|(at, turns)| {
                *turns < patience
                    && seen.map.tiles.contains_key(at)
                    && (Some(*at) == proven || plausible(at))
            })
            .map(|(at, turns)| (turns, at))
            .collect();
        nearest.sort();
        nearest.truncate(SITE_LIMIT);
        let known_luxuries = self.owned_luxuries();
        let mut sites = ranked(nearest.into_iter().map(|(turns, at)| {
            let land = |radius| {
                let owned = &owned;
                seen.map
                    .size
                    .hexes_within(at, radius)
                    .filter(move |tile| *tile != at && !owned.contains(tile))
                    .filter_map(|tile| Some(self.book.with_deposit(self.tile(tile)?)))
            };
            let early = self.new_city(EARLY_SIZE, land(1));
            let later = self.new_city(LATER_SIZE, land(WORK_RADIUS));
            let luxuries = self.luxuries(land(WORK_RADIUS).chain(self.tile(at)));
            let luxuries = luxuries.difference(&known_luxuries).count() as Points * NEW_LUXURY;
            let bars = memory.barred_sites.iter();
            let bars = bars.filter(|bar| bar.distance(at) < CITY_SPACING).count() as Points;
            Site {
                item: at,
                score: walking_score((early + later) / 2 + luxuries, turns, patience, bars),
                factors: [
                    ("early_yields", early),
                    ("later_yields", later),
                    ("new_luxuries", luxuries),
                    ("bars_nearby", bars),
                    ("turns", Points::from(turns)),
                ],
            }
        }));
        sites.retain(|site| first || site.score > 0);
        sites
    }

    pub(crate) fn settler_gain(
        &self,
        from: Hex,
        memory: &Memory,
        already_coming: usize,
    ) -> Option<Points> {
        let reserved = memory.errands(self.observation, UnitKind::Settler, None);
        let limit = 1 + self.observation.cities.len() / CITIES_PER_EXTRA_SETTLER;
        if already_coming + self.living(UnitKind::Settler) >= limit {
            return None;
        }
        let journeys = self.observation.map.journeys(future_settler(from));
        let sites = self.sites(&journeys, memory, &reserved, None, Caution::AvoidSuspected);
        each_a_city_of_its_own(sites)
            .nth(already_coming)
            .map(|site| site.score)
    }
}

impl Turn<'_> {
    pub(crate) fn settle(&mut self, outlook: &Outlook) -> Option<Decision> {
        for unit in self.waiting(outlook.observation, &[UnitKind::Settler]) {
            let journeys = self.memory.journeys(&outlook.observation.map, unit);
            let reserved =
                self.memory
                    .errands(outlook.observation, UnitKind::Settler, Some(unit.id));
            let intended = self.memory.errands.get(&unit.id).copied();
            let search =
                |caution| outlook.sites(&journeys, self.memory, &reserved, Some(unit.at), caution);
            let mut sites = search(Caution::AvoidSuspected);
            if sites.is_empty() {
                sites = search(Caution::AvoidKnown);
            }
            let continued = resume_plan(&mut sites, |site| Some(*site) == intended);
            let Some(best) = sites.first().map(|site| site.item) else {
                self.memory.errands.remove(&unit.id);
                let decision = self.explore(outlook, unit, &journeys);
                if decision.is_some() {
                    return decision;
                }
                self.finished_units.insert(unit.id);
                continue;
            };
            self.memory.errands.insert(unit.id, best);
            let order = if best == unit.at {
                Some(Order::FoundCity { settler: unit.id })
            } else {
                self.march(outlook.observation, unit, &journeys, best)
            };
            match order {
                Some(order) => {
                    let decision = Decision::new(Goal::Settle, order, &sites);
                    return Some(Decision {
                        continued,
                        ..decision
                    });
                }
                None => self.finished_units.insert(unit.id),
            };
        }
        None
    }

    pub(crate) fn claim(&mut self, outlook: &Outlook) -> Option<Decision> {
        let seen = outlook.observation;
        let affordable = seen
            .cities
            .iter()
            .filter(|city| city.purchase_cost <= seen.gold);
        let known_luxuries = outlook.owned_luxuries();
        let options = ranked(affordable.flat_map(|city| {
            let mut land = outlook.land(city);
            let before = worth(outlook.next_size(city, outlook.effects(), &land));
            let cost = price(city.purchase_cost, GOLD);
            let known_luxuries = &known_luxuries;
            seen.claimable(city)
                .filter_map(|at| {
                    let tile = outlook.book.with_deposit(outlook.tile(at)?);
                    let luxuries = outlook.luxuries([tile]);
                    let is_new = !luxuries.is_subset(known_luxuries);
                    land.push(tile);
                    let after = worth(outlook.next_size(city, outlook.effects(), &land));
                    land.pop();
                    let gain = after - before + Points::from(is_new) * NEW_LUXURY;
                    let score = gain * HORIZON * 100 / cost;
                    (score >= 100).then_some(Candidate {
                        item: (at, city.city),
                        score,
                        factors: [("yields", gain), ("cost", cost)],
                    })
                })
                .collect::<Vec<_>>()
        }));
        let (tile, city) = options.first()?.item;
        let options: Vec<_> = options
            .into_iter()
            .map(|option| Candidate {
                item: option.item.0,
                score: option.score,
                factors: option.factors,
            })
            .collect();
        Some(Decision::new(
            Goal::Claim,
            Order::BuyTile { city, tile },
            &options,
        ))
    }
}
