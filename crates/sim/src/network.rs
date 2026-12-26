use std::collections::BTreeMap;
use std::fmt;
use std::num::NonZeroU16;
use std::sync::Arc;

use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::{ActorId, Hex, MapSize};

const ANYWHERE: MapSize = MapSize {
    columns: NonZeroU16::MAX,
    rows: NonZeroU16::MAX,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoadCondition {
    #[default]
    Complete,
    Damaged,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct LinkId {
    pub from: Hex,
    pub toward: Hex,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    At(Hex),
    DeadEnd(Hex),
    Border { inside: Hex, outside: Hex },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Link {
    pub id: LinkId,
    pub ends: [Place; 2],
    pub hexes: Arc<[Hex]>,
    pub cost: u32,
    pub controller: Option<ActorId>,
    pub condition: RoadCondition,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Paved {
    pub(crate) owner: Option<ActorId>,
    pub(crate) is_center: bool,
    pub(crate) condition: RoadCondition,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Network {
    roads: BTreeMap<Hex, Paved>,
    links: BTreeMap<LinkId, Link>,
}

impl fmt::Display for RoadCondition {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str(match self {
            Self::Complete => "complete",
            Self::Damaged => "damaged",
        })
    }
}

impl fmt::Display for LinkId {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        let Self { from, toward } = self;
        write!(
            formatter,
            "{},{}>{},{}",
            from.column, from.row, toward.column, toward.row
        )
    }
}

impl std::str::FromStr for LinkId {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let hex = |text: &str| {
            let (column, row) = text.split_once(',')?;
            Some(Hex {
                column: column.parse().ok()?,
                row: row.parse().ok()?,
            })
        };
        text.split_once('>')
            .and_then(|(from, toward)| {
                Some(Self {
                    from: hex(from)?,
                    toward: hex(toward)?,
                })
            })
            .ok_or_else(|| format!("{text:?} is not a link; expected one like \"5,2>4,2\""))
    }
}

impl Serialize for LinkId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for LinkId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse().map_err(D::Error::custom)
    }
}

impl Place {
    pub(crate) fn node(self) -> (Hex, Hex) {
        match self {
            Self::At(at) | Self::DeadEnd(at) => (at, at),
            Self::Border { inside, outside } => (inside.min(outside), inside.max(outside)),
        }
    }

    fn outside(self) -> Option<Hex> {
        match self {
            Self::Border { outside, .. } => Some(outside),
            Self::At(_) | Self::DeadEnd(_) => None,
        }
    }
}

impl Link {
    pub fn steps(&self) -> impl Iterator<Item = (Hex, Hex)> + Clone {
        let along = self.hexes.windows(2);
        let along = along.flat_map(|pair| [(pair[0], pair[1]), (pair[1], pair[0])]);
        along.chain(self.ends.into_iter().filter_map(|end| match end {
            Place::At(_) => None,
            Place::DeadEnd(at) => Some((at, at)),
            Place::Border { inside, outside } => Some((inside, outside)),
        }))
    }
}

impl Network {
    pub(crate) fn derive(roads: BTreeMap<Hex, Paved>) -> Self {
        let mut network = Self {
            roads,
            links: BTreeMap::new(),
        };
        let everywhere = network.roads.keys();
        let ends = everywhere.filter(|&&at| {
            network.is_place(at) || network.onward(at).any(|next| network.is_border(at, next))
        });
        network.links = ends
            .flat_map(|&at| network.links_over(at))
            .map(|link| (link.id, link))
            .collect();
        network
    }

    pub(crate) fn road(&self, at: Hex) -> Option<Paved> {
        self.roads.get(&at).copied()
    }

    pub(crate) fn links(&self) -> impl Iterator<Item = &Link> {
        self.links.values()
    }

    pub(crate) fn link(&self, id: LinkId) -> Option<&Link> {
        self.links.get(&id)
    }

    pub(crate) fn set(&mut self, at: Hex, road: Option<Paved>) {
        for link in self.links_around(at) {
            self.links.remove(&link.id);
        }
        match road {
            Some(road) => self.roads.insert(at, road),
            None => self.roads.remove(&at),
        };
        for link in self.links_around(at) {
            self.links.insert(link.id, link);
        }
    }

    fn links_around(&self, at: Hex) -> Vec<Link> {
        ANYWHERE
            .neighbors(at)
            .chain([at])
            .filter(|near| self.roads.contains_key(near))
            .flat_map(|near| self.links_over(near))
            .collect()
    }

    fn links_over(&self, at: Hex) -> impl Iterator<Item = Link> {
        self.onward(at)
            .filter_map(move |next| self.link_through(at, next))
    }

    fn onward(&self, at: Hex) -> impl Iterator<Item = Hex> {
        ANYWHERE
            .neighbors(at)
            .filter(|next| self.roads.contains_key(next))
    }

    fn is_place(&self, at: Hex) -> bool {
        self.roads[&at].is_center || self.onward(at).count() != 2
    }

    fn is_border(&self, at: Hex, next: Hex) -> bool {
        self.roads[&at].owner != self.roads[&next].owner
    }

    fn follow(&self, from: Hex, came: Hex) -> Option<(Vec<Hex>, Place)> {
        let (mut before, mut at) = (came, from);
        let mut hexes = vec![from];
        loop {
            if self.is_place(at) {
                let is_dead_end = !self.roads[&at].is_center && self.onward(at).count() < 2;
                let end = if is_dead_end {
                    Place::DeadEnd(at)
                } else {
                    Place::At(at)
                };
                return Some((hexes, end));
            }
            let next = self.onward(at).find(|&next| next != before)?;
            if self.is_border(at, next) {
                let (inside, outside) = (at, next);
                return Some((hexes, Place::Border { inside, outside }));
            }
            if next == from {
                return None;
            }
            hexes.push(next);
            (before, at) = (at, next);
        }
    }

    fn link_through(&self, at: Hex, next: Hex) -> Option<Link> {
        let (mut hexes, first) = self.follow(at, next)?;
        hexes.reverse();
        let last = if self.is_border(at, next) {
            let (inside, outside) = (at, next);
            Place::Border { inside, outside }
        } else {
            let (rest, last) = self.follow(next, at)?;
            hexes.extend(rest);
            last
        };
        if first.node() == last.node() {
            return None;
        }
        let mut ends = [first, last];
        let leaving = |from: Hex, inward: Option<&Hex>, [near, far]: [Place; 2]| {
            let toward = near.outside().or(inward.copied()).or(far.outside());
            let toward = toward.expect("a link has at least one step");
            LinkId { from, toward }
        };
        let forward = leaving(hexes[0], hexes.get(1), ends);
        let backward = hexes[..hexes.len() - 1].last();
        let backward = leaving(hexes[hexes.len() - 1], backward, [last, first]);
        if backward < forward {
            hexes.reverse();
            ends.reverse();
        }
        let borders = ends.iter().filter(|end| end.outside().is_some()).count();
        let conditions = hexes.iter().map(|at| self.roads[at].condition);
        Some(Link {
            id: forward.min(backward),
            ends,
            cost: (hexes.len() - 1 + borders) as u32,
            controller: self.roads[&at].owner,
            condition: conditions.max().expect("a link has at least one hex"),
            hexes: hexes.into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    fn hex(column: u16, row: u16) -> Hex {
        Hex { column, row }
    }

    fn row(owners: &[u32]) -> BTreeMap<Hex, Paved> {
        let paved = |owner: u32| Paved {
            owner: (owner > 0).then_some(ActorId(owner)),
            is_center: false,
            condition: RoadCondition::Complete,
        };
        let hexes = (0..).map(|column| hex(column, 0));
        hexes
            .zip(owners.iter().map(|&owner| paved(owner)))
            .collect()
    }

    fn summary(network: &Network) -> Vec<(String, usize, u32, Option<u32>)> {
        let links = network.links();
        links
            .map(|link| {
                let controller = link.controller.map(|actor| actor.0);
                (link.id.to_string(), link.hexes.len(), link.cost, controller)
            })
            .collect()
    }

    #[test]
    fn a_road_across_two_borders_is_three_links_each_with_one_controller() {
        let network = Network::derive(row(&[1, 1, 2, 2, 2, 0]));
        let expected = [
            ("0,0>1,0", 2, 2, Some(1)),
            ("2,0>1,0", 3, 4, Some(2)),
            ("5,0>4,0", 1, 1, None),
        ];
        let expected = expected.map(|(id, hexes, cost, owner)| (id.into(), hexes, cost, owner));
        assert_eq!(summary(&network), expected);
    }

    #[test]
    fn a_single_foreign_hex_in_the_way_is_a_link_of_its_own() {
        let network = Network::derive(row(&[1, 2, 1]));
        let pass = network
            .links()
            .find(|link| link.controller == Some(ActorId(2)));
        let pass = pass.unwrap();
        assert_eq!((pass.hexes.len(), pass.cost), (1, 2));
        let steps: Vec<_> = pass.steps().collect();
        assert_eq!(steps, [(hex(1, 0), hex(0, 0)), (hex(1, 0), hex(2, 0))]);
    }

    #[test]
    fn a_ring_without_a_city_or_junction_joins_nothing_and_a_city_on_it_still_joins_nothing() {
        let ring = ANYWHERE.neighbors(hex(5, 5));
        let mut roads: BTreeMap<_, _> = ring.zip(row(&[1; 6]).into_values()).collect();
        assert_eq!(Network::derive(roads.clone()).links().count(), 0);
        roads.values_mut().next().unwrap().is_center = true;
        assert_eq!(Network::derive(roads).links().count(), 0);
    }

    #[test]
    fn after_each_of_500_random_changes_the_links_equal_a_full_derivation() {
        let mut state = 22_u64;
        let mut roll = |sides: u64| {
            state = state
                .wrapping_mul(0x5851f42d4c957f2d)
                .wrapping_add(0x14057b7ef767814f);
            (state >> 33) % sides
        };
        let mut network = Network::default();
        let mut roads = BTreeMap::new();
        let mut kinds = BTreeSet::new();
        for change in 0..500 {
            let at = hex(roll(9) as u16, roll(9) as u16);
            let road = (roll(6) > 0).then(|| Paved {
                owner: (at.column > 2).then_some(ActorId(1 + u32::from(at.row > 4))),
                is_center: roll(12) == 0,
                condition: match roll(6) {
                    0 => RoadCondition::Damaged,
                    _ => RoadCondition::Complete,
                },
            });
            network.set(at, road);
            match road {
                Some(road) => roads.insert(at, road),
                None => roads.remove(&at),
            };
            assert_eq!(network, Network::derive(roads.clone()), "change {change}");
            kinds.extend(
                network
                    .links()
                    .map(|link| (link.hexes.len().min(4), link.cost.min(4))),
            );
        }
        assert!(kinds.len() > 6, "{kinds:?}");
    }

    #[test]
    fn a_link_id_reads_back_as_written() {
        let id: LinkId = "12,3>11,4".parse().unwrap();
        assert_eq!(id.to_string(), "12,3>11,4");
        for wrong in ["", "12,3", "12,3>11", "p1", "1,2>3,x"] {
            assert!(wrong.parse::<LinkId>().is_err(), "{wrong}");
        }
    }
}
