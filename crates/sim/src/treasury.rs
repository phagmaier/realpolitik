use std::cmp::Reverse;
use std::collections::BTreeMap;

use serde::Serialize;

use crate::civilian::nearest_place;
use crate::{
    CityId, CityView, Effects, Hex, MapView, Observation, Output, Product, ProductKind, Quantity,
    Refusal, Rulebook, Stocks, Unit, UnitKind,
};

const GOLD_PER_PRODUCTION: i128 = 3;
const SHARE_SAVED: i128 = 2;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Bill {
    pub city: CityId,
    pub building: String,
    pub gold: Quantity,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Upkeep {
    pub units: Quantity,
    pub roads: Quantity,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Payment {
    pub upkeep: Upkeep,
    pub closed: Vec<Bill>,
    pub reopened: Vec<Bill>,
    pub disbanded: Option<Unit>,
    pub let_go: Quantity,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Purchase<'a> {
    pub product: Product<'a>,
    pub price: Quantity,
    pub saves: Quantity,
    pub refusal: Option<Refusal>,
}

pub(crate) struct Customer<'a> {
    pub(crate) city: CityId,
    pub(crate) at: Hex,
    pub(crate) population: u32,
    pub(crate) gold: Quantity,
    pub(crate) effects: &'a Effects,
    pub(crate) resources: &'a Stocks,
    pub(crate) map: &'a MapView,
}

pub(crate) struct Works<'a> {
    pub(crate) queue: &'a [String],
    pub(crate) progress: &'a BTreeMap<String, Quantity>,
    pub(crate) left_over: Quantity,
    pub(crate) invested: &'a BTreeMap<String, Quantity>,
}

fn price(production: Quantity) -> Quantity {
    Quantity(production.0 * GOLD_PER_PRODUCTION)
}

fn half_in_whole_units(production: Quantity) -> Quantity {
    Quantity(production.0 / SHARE_SAVED / 100 * 100)
}

pub(crate) fn first_to_leave(units: &[Unit]) -> Option<Unit> {
    let rank = |kind| match kind {
        UnitKind::Settler => 2,
        UnitKind::Worker => 1,
        UnitKind::Scout | UnitKind::Warrior | UnitKind::Swordsman => 0,
    };
    let units = units.iter().copied();
    units.min_by_key(|unit| (rank(unit.kind), Reverse(unit.id)))
}

impl Upkeep {
    pub fn total(self) -> Quantity {
        self.units + self.roads
    }
}

impl Payment {
    pub(crate) fn settle(
        gold: Quantity,
        income: Quantity,
        upkeep: Upkeep,
        effects: &mut Effects,
        book: &Rulebook,
        units: &[Unit],
    ) -> (Self, Quantity) {
        let was_closed = |bill: &Bill| effects.closed(bill.city).contains(&bill.building);
        let bills = effects.bills(&book.content);
        let (closed_before, open_before): (Vec<_>, Vec<_>) =
            bills.iter().cloned().partition(was_closed);
        let mut left = gold + income - upkeep.total();
        for bill in &closed_before {
            left = left - bill.gold;
        }
        let mut closing = 0;
        while left < Quantity::ZERO && closing < bills.len() {
            left = left + bills[closing].gold;
            closing += 1;
        }
        let closing = &bills[..closing];
        effects.close_only(closing.iter());
        let is_short = left < Quantity::ZERO;
        let leaves = is_short && upkeep.units > Quantity::ZERO;
        let (kept, let_go) = if is_short {
            (Quantity::ZERO, Quantity::ZERO - left)
        } else {
            (left, Quantity::ZERO)
        };
        let closes = |bill: &Bill| closing.contains(bill);
        let payment = Self {
            upkeep,
            closed: open_before.into_iter().filter(closes).collect(),
            reopened: closed_before.into_iter().filter(|it| !closes(it)).collect(),
            disbanded: leaves.then(|| first_to_leave(units)).flatten(),
            let_go,
        };
        (payment, kept)
    }
}

impl Rulebook {
    pub fn building_upkeep(&self, id: &str) -> Quantity {
        Quantity::whole(self.content.upkeep(id).into())
    }

    pub fn before_upkeep(&self, effects: &Effects, city: CityId, output: Output) -> Output {
        Output {
            gold: output.gold + effects.upkeep_in(&self.content, city),
            ..output
        }
    }

    pub fn upkeep(&self, units: usize, road_hexes: usize) -> Upkeep {
        let Some(rates) = self.content.rates else {
            return Upkeep::default();
        };
        let paid = units.saturating_sub(rates.free_units.into()) as i64;
        let hexes = road_hexes as i64 / i64::from(rates.road_hexes_per_gold.get());
        Upkeep {
            units: Quantity::whole(paid * i64::from(rates.gold_per_unit)),
            roads: Quantity::whole(hexes),
        }
    }

    pub fn free_units(&self) -> Option<u16> {
        self.content.rates.map(|rates| rates.free_units)
    }

    pub fn road_hexes_per_gold(&self) -> Option<u16> {
        self.content
            .rates
            .map(|rates| rates.road_hexes_per_gold.get())
    }

    pub fn cost_in(&self, city: &CityView, id: &str) -> Option<Quantity> {
        let cost = self.product(id)?.cost?;
        Some(cost - city.invested.get(id).copied().unwrap_or_default())
    }

    pub(crate) fn hire(
        &self,
        id: &str,
        customer: &Customer,
    ) -> Result<(UnitKind, Quantity, Hex), Refusal> {
        let product = self.product(id);
        let Some((product, ProductKind::Unit(kind))) = product.map(|it| (it, it.kind)) else {
            return Err(Refusal::NotForSale(id.to_owned()));
        };
        self.check_queue(
            &[id.to_owned()],
            customer.city,
            customer.population,
            &[],
            customer.effects,
            customer.resources,
        )?;
        let price = price(product.cost.expect("every unit has a cost"));
        if customer.gold < price {
            return Err(Refusal::InsufficientGold);
        }
        let place = nearest_place(customer.map, kind, customer.at);
        Ok((kind, price, place.ok_or(Refusal::NoRoom(kind))?))
    }

    fn savings(&self, id: &str, works: &Works) -> Result<Quantity, Refusal> {
        let is_queued = works.queue.iter().any(|queued| queued == id);
        let product = self.product(id).filter(|_| is_queued);
        let building = product.filter(|product| product.kind == ProductKind::Building);
        let Some(cost) = building.and_then(|product| product.cost) else {
            return Err(Refusal::NoBuildingQueued(id.to_owned()));
        };
        if works.invested.contains_key(id) {
            return Err(Refusal::InvestedBefore(id.to_owned()));
        }
        let mut paid = works.progress.get(id).copied().unwrap_or_default();
        if works.queue.first().is_some_and(|first| first == id) {
            paid = paid + works.left_over;
        }
        let saves = half_in_whole_units(cost - paid);
        if saves > Quantity::ZERO {
            Ok(saves)
        } else {
            Err(Refusal::NearlyDone(id.to_owned()))
        }
    }

    pub(crate) fn invest(
        &self,
        id: &str,
        works: &Works,
        gold: Quantity,
    ) -> Result<(Quantity, Quantity), Refusal> {
        let saves = self.savings(id, works)?;
        let price = price(saves);
        if gold < price {
            return Err(Refusal::InsufficientGold);
        }
        Ok((saves, price))
    }

    pub(crate) fn check_investment(
        &self,
        id: &str,
        saved: Quantity,
        built: bool,
    ) -> Result<(), String> {
        let cost = self.product(id).filter(|_| self.content.is_building(id));
        let most = cost.and_then(|product| product.cost);
        let is_possible = most.is_some_and(|cost| {
            let is_whole = saved.0 % 100 == 0;
            is_whole && saved > Quantity::ZERO && saved <= half_in_whole_units(cost)
        });
        if built || !is_possible {
            return Err(format!("invalid saved investment in {id:?}"));
        }
        Ok(())
    }
}

impl CityView {
    fn works(&self) -> Works<'_> {
        Works {
            queue: &self.queue,
            progress: &self.progress,
            left_over: self.production_overflow,
            invested: &self.invested,
        }
    }

    pub fn with_investment(&self, purchase: &Purchase) -> Self {
        let mut city = self.clone();
        city.invested
            .insert(purchase.product.id.to_owned(), purchase.saves);
        city
    }
}

impl Observation {
    pub fn bills(&self, book: &Rulebook) -> Vec<Bill> {
        self.effects.bills(&book.content)
    }

    pub fn is_closed(&self, bill: &Bill) -> bool {
        self.effects.closed(bill.city).contains(&bill.building)
    }

    pub fn gold_each_turn(&self, book: &Rulebook) -> Quantity {
        let cities = self.cities.iter();
        let income = cities.fold(Quantity::ZERO, |sum, city| sum + city.output.gold);
        let bills = self.bills(book).into_iter();
        let unpaid = bills.filter(|bill| self.is_closed(bill));
        let unpaid = unpaid.fold(Quantity::ZERO, |sum, bill| sum + bill.gold);
        income - self.upkeep.total() - unpaid
    }

    pub fn purchases<'a>(&self, book: &'a Rulebook, city: &'a CityView) -> Vec<Purchase<'a>> {
        let customer = Customer {
            city: city.city,
            at: city.at,
            population: city.population,
            gold: self.gold,
            effects: &self.effects,
            resources: &city.resources,
            map: &self.map,
        };
        let units = book.content.entries.keys();
        let units = units.filter_map(|id| book.product(id));
        let units = units.filter(|product| matches!(product.kind, ProductKind::Unit(_)));
        let hires = units.map(|product| Purchase {
            price: price(product.cost.unwrap_or_default()),
            saves: Quantity::ZERO,
            refusal: book.hire(product.id, &customer).err(),
            product,
        });
        let queued = city.queue.iter().filter_map(|id| book.product(id));
        let buildings = queued.filter(|product| product.kind == ProductKind::Building);
        let investments = buildings.map(|product| {
            let saves = book.savings(product.id, &city.works());
            let saves = saves.unwrap_or_default();
            Purchase {
                product,
                price: price(saves),
                saves,
                refusal: book.invest(product.id, &city.works(), self.gold).err(),
            }
        });
        investments.chain(hires).collect()
    }
}
