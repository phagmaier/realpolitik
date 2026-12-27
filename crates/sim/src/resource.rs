use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Deserializer, Serialize};

use crate::interned::interned;
use crate::{
    CityId, CityView, Climate, Connection, Delivery, Effects, Feature, Hex, Improvement,
    Observation, Rulebook, TileDefinition, Unit,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Resource(&'static str);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceKind {
    Bonus,
    Luxury,
    Strategic,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Deposit {
    pub kind: ResourceKind,
    pub improvement: Improvement,
    pub found: Option<Found>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Found {
    pub climates: Vec<Climate>,
    pub feature: Option<Feature>,
    pub deposits: u16,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Stock {
    pub supply: u32,
    pub used: u32,
    pub spare: u32,
    pub short: u32,
}

pub type Stocks = BTreeMap<Resource, Stock>;

pub(crate) struct Holder<'a> {
    pub city: CityId,
    pub at: Hex,
    pub territory: &'a BTreeSet<Hex>,
    pub queue: &'a [String],
    pub connection: &'a Connection,
}

#[derive(Clone, Copy, Default)]
struct Share {
    supply: u32,
    used: u32,
}

impl Resource {
    pub fn named(id: &str) -> Self {
        Self(interned(id))
    }

    pub fn id(self) -> &'static str {
        self.0
    }
}

impl<'de> Deserialize<'de> for Resource {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(|id| Self::named(&id))
    }
}

impl Share {
    fn stock(self) -> Stock {
        Stock {
            supply: self.supply,
            used: self.used,
            spare: self.supply.saturating_sub(self.used),
            short: self.used.saturating_sub(self.supply),
        }
    }
}

impl Rulebook {
    pub fn missing_technology(&self, resource: Resource, effects: &Effects) -> Option<&str> {
        self.technology_missing_for(self.connected_by(resource)?, effects)
    }

    pub fn technology_missing_for(
        &self,
        improvement: Improvement,
        effects: &Effects,
    ) -> Option<&str> {
        let technology = self.content.unlocked_by.get(improvement.id())?;
        (!effects.has(technology)).then_some(technology)
    }

    fn supplied(
        &self,
        tile: TileDefinition,
        is_center: bool,
        effects: &Effects,
    ) -> Option<Resource> {
        let resource = tile.resource?;
        let deposit = self.content.resources.get(&resource)?;
        let connects = deposit.improvement;
        let is_connected = if is_center {
            self.missing_technology(resource, effects).is_none()
        } else {
            tile.improvement == Some(connects)
        };
        (is_connected && deposit.kind != ResourceKind::Bonus).then_some(resource)
    }

    pub(crate) fn stocks(
        &self,
        effects: &Effects,
        cities: &[Holder],
        units: &[Unit],
        pending: &VecDeque<Delivery>,
        tile: impl Fn(Hex) -> Option<TileDefinition>,
    ) -> Vec<Stocks> {
        let mut shares = BTreeMap::<Resource, (Share, Vec<Share>)>::new();
        let mut share_of = |resource, city: Option<usize>, change: fn(&mut Share, u32), count| {
            let (homeless, own) = shares
                .entry(resource)
                .or_insert_with(|| (Share::default(), vec![Share::default(); cities.len()]));
            change(city.map_or(homeless, |index| &mut own[index]), count);
        };
        let add_supply = |share: &mut Share, count| share.supply += count;
        let add_use = |share: &mut Share, count| share.used += count;
        for (index, city) in cities.iter().enumerate() {
            for tile in city.territory.iter().filter_map(|&at| tile(at)) {
                if let Some(resource) = self.supplied(tile, tile.at == city.at, effects) {
                    share_of(resource, Some(index), add_supply, 1);
                }
            }
            let products = city.queue.iter().filter_map(|id| self.product(id));
            for resource in products.filter_map(|product| product.needs) {
                share_of(resource, Some(index), add_use, 1);
            }
        }
        let living = units.iter().map(|unit| (unit.kind, unit.supplied_by, 1));
        let coming = pending
            .iter()
            .map(|delivery| (delivery.kind, delivery.supplied_by, delivery.count));
        for (kind, supplied_by, count) in living.chain(coming) {
            if let Some(resource) = self.content.needed_by(kind) {
                let home = cities
                    .iter()
                    .position(|city| supplied_by == Some(city.city));
                share_of(resource, home, add_use, count);
            }
        }
        let mut stocks = vec![Stocks::new(); cities.len()];
        for (resource, (homeless, own)) in shares {
            for (stocks, stock) in stocks.iter_mut().zip(divided(cities, homeless, &own)) {
                stocks.insert(resource, stock);
            }
        }
        stocks
    }
}

fn divided(cities: &[Holder], homeless: Share, own: &[Share]) -> Vec<Stock> {
    let mut pool = homeless;
    let mut empire = homeless;
    for (city, share) in cities.iter().zip(own) {
        empire.supply += share.supply;
        empire.used += share.used;
        if city.connection.is_isolated() {
            pool.used += share.stock().short;
        } else {
            pool.supply += share.supply;
            pool.used += share.used;
        }
    }
    let divided = cities.iter().zip(own).map(|(city, share)| {
        if !city.connection.is_isolated() {
            return pool.stock();
        }
        let alone = share.stock();
        Stock {
            used: alone.used - alone.short,
            spare: alone.spare.min(empire.stock().spare),
            ..alone
        }
    });
    divided.collect()
}

impl Observation {
    pub(crate) fn stocks<'a>(
        &self,
        book: &Rulebook,
        cities: impl IntoIterator<Item = &'a CityView>,
        connections: &[Connection],
    ) -> Vec<Stocks> {
        let cities = cities.into_iter().zip(connections);
        let holders = cities.map(|(city, connection)| Holder {
            city: city.city,
            at: city.at,
            territory: &city.territory,
            queue: &city.queue,
            connection,
        });
        book.stocks(
            &self.effects,
            &holders.collect::<Vec<_>>(),
            &self.map.units,
            &self.pending,
            |at| self.map.tiles.get(&at).map(|seen| seen.tile),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Route;

    fn roll(state: &mut u64, sides: u64) -> u32 {
        *state = state
            .wrapping_mul(0x5851f42d4c957f2d)
            .wrapping_add(0x14057b7ef767814f);
        ((*state >> 33) % sides) as u32
    }

    #[test]
    fn a_spare_unit_is_always_there_for_the_city_that_is_offered_it() {
        let at = Hex { column: 0, row: 0 };
        let territory = BTreeSet::new();
        let connected = Connection::Connected(Route {
            cost: 0,
            uncertain: false,
            links: Vec::new(),
        });
        let isolated = Connection::Isolated {
            unhappy: 0,
            blocked_by: Vec::new(),
        };
        let mut state = 21;
        let (mut offered, mut withheld) = (0, 0);
        for _ in 0..2_000 {
            let cities: Vec<_> = (0..4)
                .map(|index| Holder {
                    city: CityId(index + 1),
                    at,
                    territory: &territory,
                    queue: &[],
                    connection: match roll(&mut state, 2) {
                        0 if index > 0 => &isolated,
                        _ => &connected,
                    },
                })
                .collect();
            let mut shares: Vec<_> = (0..4)
                .map(|_| Share {
                    supply: roll(&mut state, 4),
                    used: roll(&mut state, 3),
                })
                .collect();
            let homeless = Share {
                supply: 0,
                used: roll(&mut state, 2),
            };
            let total = |shares: &[Share]| {
                let supply: u32 = shares.iter().map(|share| share.supply).sum();
                let used: u32 = shares.iter().map(|share| share.used).sum();
                (supply, homeless.used + used)
            };
            for index in 0..4 {
                let before = divided(&cities, homeless, &shares);
                let (supply, used) = total(&shares);
                if before[index].spare == 0 {
                    withheld += u32::from(shares[index].supply > shares[index].used);
                    continue;
                }
                assert!(used < supply, "{before:?}");
                shares[index].used += 1;
                let after = divided(&cities, homeless, &shares);
                assert_eq!(after[index].spare, before[index].spare - 1);
                for (before, after) in before.iter().zip(&after) {
                    assert_eq!((after.supply, after.short), (before.supply, before.short));
                }
                offered += 1;
            }
        }
        assert!(offered > 500 && withheld > 500, "{offered} {withheld}");
    }
}
