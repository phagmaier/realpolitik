use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use sim::{
    CityId, CityView, Effect, Hex, Kind, Observation, Order, Product, ProductKind, Purchase,
    Quantity, Resource, Rulebook, UnitKind,
};

use crate::growth::is_soldier;
use crate::outlook::{FOOD, GOLD, HORIZON, Job, Outlook, PRODUCTION, price};
use crate::trace::{Candidate, Decision, Goal, Points, ranked};
use crate::{Memory, Turn};

const TURNS_IN_RESERVE: Points = 5;
const SHORTAGE_FORESEEN: Points = 10;
const SOLVENT_FOR: Points = 20;
const TURNS_TO_SAVE_UP: Points = 10;
const WORTH_ITS_PRICE: Points = 100;

pub(crate) struct Finances {
    gold: Points,
    each_turn: Points,
    coming_upkeep: Points,
    reserve: Points,
}

impl Finances {
    pub(crate) fn weight_of_gold(&self) -> Points {
        if self.gold + SHORTAGE_FORESEEN * self.each_turn < self.reserve {
            FOOD
        } else {
            GOLD
        }
    }

    pub(crate) fn bears(&self, more_each_turn: Points) -> bool {
        let each_turn = self.each_turn - self.coming_upkeep - more_each_turn;
        more_each_turn <= 0 || self.gold + SOLVENT_FOR * each_turn >= 0
    }

    fn to_spend(&self) -> Points {
        self.gold - self.reserve
    }

    fn soon_to_spend(&self) -> Points {
        self.to_spend() + TURNS_TO_SAVE_UP * self.each_turn
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Wish {
    Land(Hex, CityId),
    Investment(CityId, String),
    Civilian(CityId, String),
}

type Offer = Candidate<Wish, 2>;

impl fmt::Display for Wish {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Land(at, _) => at.fmt(formatter),
            Self::Investment(city, id) => write!(formatter, "investment in {id}, city {}", city.0),
            Self::Civilian(city, id) => write!(formatter, "{id}, city {}", city.0),
        }
    }
}

fn upkeep_of_units(observation: &Observation, book: &Rulebook, more: usize) -> Points {
    let units = observation.map.units.len();
    let cost = |units| book.upkeep(units, 0).units.hundredths();
    cost(units + more) - cost(units)
}

fn upkeep_of(
    observation: &Observation,
    book: &Rulebook,
    city: &CityView,
    product: Product,
) -> Points {
    let id = product.id;
    match product.kind {
        ProductKind::Building => {
            let grants = |effect: &Effect| matches!(effect.kind, Kind::Grant(_));
            let workers = if book.effects(id).iter().any(grants) {
                let effects = &observation.effects;
                let built = effects.with_building(book.content(), id, city.city, observation.round);
                built.map_or(0, |(_, workers)| workers)
            } else {
                0
            };
            let building = book.building_upkeep(id).hundredths();
            building + upkeep_of_units(observation, book, workers as usize)
        }
        ProductKind::Unit(UnitKind::Settler) | ProductKind::Process => 0,
        ProductKind::Unit(_) => upkeep_of_units(observation, book, 1),
    }
}

impl Outlook<'_> {
    pub(crate) fn finances(observation: &Observation, book: &Rulebook) -> Finances {
        let bills = observation.bills(book);
        let bills: Points = bills.iter().map(|bill| bill.gold.hundredths()).sum();
        let coming = observation.cities.iter().filter_map(|city| {
            let product = book.product(city.queue.first()?)?;
            Some(upkeep_of(observation, book, city, product))
        });
        let coming_upkeep = coming.sum();
        let upkeep = observation.upkeep.total().hundredths() + bills + coming_upkeep;
        Finances {
            gold: observation.gold.hundredths(),
            each_turn: observation.gold_each_turn(book).hundredths(),
            coming_upkeep,
            reserve: upkeep * TURNS_IN_RESERVE,
        }
    }

    pub(crate) fn upkeep_of_units(&self, more: usize) -> Points {
        upkeep_of_units(self.observation, self.book, more)
    }

    pub(crate) fn upkeep_of_road(&self, hexes: usize) -> Points {
        let per_gold = self.book.road_hexes_per_gold();
        per_gold.map_or(0, |per_gold| hexes as Points * 100 / Points::from(per_gold))
    }

    pub(crate) fn could_keep(&self, city: &CityView, product: Product) -> bool {
        let current = city.queue.first().and_then(|id| self.book.product(id));
        let is_process = current.is_some_and(|it| it.kind == ProductKind::Process);
        let ends_with_the_process = if is_process && product.kind != ProductKind::Process {
            let land = self.land(city);
            let usual = self.forecast(city, city.population, self.effects(), &land);
            (city.full_output.gold - usual.total.gold).hundredths()
        } else {
            0
        };
        let upkeep = upkeep_of(self.observation, self.book, city, product);
        upkeep == 0 || self.finances.bears(upkeep + ends_with_the_process)
    }

    fn offer(&self, item: Wish, gain: Points, cost: Points) -> Option<Offer> {
        let score = gain * 100 / cost;
        (score >= WORTH_ITS_PRICE).then_some(Candidate {
            item,
            score,
            factors: [("gain", gain), ("cost", cost)],
        })
    }

    fn land_on_offer(&self, city: &CityView, known_luxuries: &BTreeSet<Resource>) -> Vec<Offer> {
        let mut land = self.land(city);
        let before = self.next_size(city, self.effects(), &land);
        let mood = self.next_mood(city, self.effects(), before);
        let before = self.worth(before);
        let mut from_a_luxury = None;
        let cost = price(city.purchase_cost, self.gold);
        let claimable = self.observation.claimable(city);
        let offers = claimable.filter_map(|at| {
            let tile = self.book.with_deposit(self.tile(at)?);
            let luxury = self.luxuries([tile]).into_iter().next();
            let luxury = luxury.filter(|luxury| !known_luxuries.contains(luxury));
            land.push(tile);
            let after = self.next_size(city, self.effects(), &land);
            land.pop();
            let mut gain = self.worth(after) - before;
            gain += self.mood_gain(mood, self.next_mood(city, self.effects(), after));
            if let Some(luxury) = luxury {
                gain += *from_a_luxury.get_or_insert_with(|| self.gain_from_a_luxury_in(city));
                gain += self.gain_from_supplying(luxury, city);
            }
            self.offer(Wish::Land(at, city.city), gain * HORIZON, cost)
        });
        offers.collect()
    }

    fn investment(&self, city: &CityView, purchase: &Purchase) -> Option<Offer> {
        let id = purchase.product.id;
        let usual = self.book.turns_to_finish(city, id)?;
        let sooner = self
            .book
            .turns_to_finish(&city.with_investment(purchase), id)?;
        let gain = self.building_gain(city, self.effects(), id) * (usual - sooner)
            + price(purchase.saves, PRODUCTION);
        let wish = Wish::Investment(city.city, id.to_owned());
        self.offer(wish, gain, price(purchase.price, self.gold))
    }

    fn civilian(
        &self,
        city: &CityView,
        purchase: &Purchase,
        memory: &Memory,
        jobs: &[Job],
    ) -> Option<Offer> {
        let (gain, regrowth) = match purchase.product.kind {
            ProductKind::Unit(UnitKind::Settler) => {
                let expected = self.expected(UnitKind::Settler);
                let gain = self.settler_gain(city.at, memory, expected)?;
                (gain, price(city.food_to_grow, FOOD))
            }
            ProductKind::Unit(UnitKind::Worker) if self.finances.bears(self.upkeep_of_units(1)) => {
                (self.gain_from_workers_on(jobs, 1), 0)
            }
            _ => return None,
        };
        let wish = Wish::Civilian(city.city, purchase.product.id.to_owned());
        let cost = price(purchase.price, self.gold) + regrowth;
        self.offer(wish, gain * HORIZON, cost)
    }

    fn offers(&self, memory: &Memory) -> Vec<(Offer, Points)> {
        let within_reach = |cost: Quantity| cost.hundredths() <= self.finances.soon_to_spend();
        let known_luxuries = self.owned_luxuries();
        let mut offers = Vec::new();
        let mut jobs = None;
        for city in &self.observation.cities {
            if within_reach(city.purchase_cost) {
                let land = self.land_on_offer(city, &known_luxuries).into_iter();
                offers.extend(land.map(|offer| (offer, city.purchase_cost.hundredths())));
            }
            for purchase in self.observation.purchases(self.book, city) {
                let is_possible = matches!(
                    purchase.refusal,
                    None | Some(sim::Refusal::InsufficientGold)
                );
                if !is_possible
                    || !within_reach(purchase.price)
                    || is_soldier(purchase.product.kind)
                {
                    continue;
                }
                let offer = match purchase.product.kind {
                    ProductKind::Building => self.investment(city, &purchase),
                    _ => {
                        let jobs = jobs.get_or_insert_with(|| self.jobs(self.effects()));
                        self.civilian(city, &purchase, memory, jobs)
                    }
                };
                offers.extend(offer.map(|offer| (offer, purchase.price.hundredths())));
            }
        }
        offers
    }
}

impl Turn<'_> {
    pub(crate) fn spend(&mut self, outlook: &Outlook) -> Option<Decision> {
        let offers = outlook.offers(self.memory);
        let prices: BTreeMap<_, _> = offers
            .iter()
            .map(|(offer, price)| (offer.item.clone(), *price))
            .collect();
        let options = ranked(offers.into_iter().map(|(offer, _)| offer));
        let best = options.first()?;
        if prices[&best.item] > outlook.finances.to_spend() {
            return None;
        }
        let (goal, order) = match best.item.clone() {
            Wish::Land(tile, city) => (Goal::Claim, Order::BuyTile { city, tile }),
            Wish::Investment(city, building) => (Goal::Invest, Order::Invest { city, building }),
            Wish::Civilian(city, product) => (Goal::Hire, Order::BuyUnit { city, product }),
        };
        Some(Decision::new(goal, order, &options))
    }
}
