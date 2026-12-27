use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use crate::{Effects, Hex, Improvement, Observation, Rulebook};

const ROUND_TO_REACH_THE_NEXT_HEX: u16 = 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoadWay {
    pub path: Vec<Hex>,
    pub unpaved: Vec<Hex>,
    pub rounds: u16,
}

pub struct RoadWays<'a> {
    observation: &'a Observation,
    survey: Survey<'a>,
    capital: Hex,
    ways: BTreeMap<Hex, (Labor, Hex)>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Labor {
    rounds: u16,
    steps: u16,
}

struct Survey<'a> {
    observation: &'a Observation,
    own: BTreeSet<Hex>,
    granted: BTreeSet<(Hex, Hex)>,
    underway: BTreeMap<Hex, u16>,
}

impl<'a> Survey<'a> {
    fn new(observation: &'a Observation, road: Improvement) -> Self {
        let own = observation.cities.iter().flat_map(|city| &city.territory);
        let permitted = observation.links.iter().filter(|known| known.permitted);
        let projects = observation.projects.iter();
        Self {
            observation,
            own: own.copied().collect(),
            granted: permitted.flat_map(|known| known.link.steps()).collect(),
            underway: projects
                .filter(|project| project.improvement == road)
                .map(|project| (project.at, project.remaining))
                .collect(),
        }
    }

    fn rounds_to_pave(&self, at: Hex, lay: impl Fn(Hex) -> Option<u16>) -> Option<u16> {
        let seen = self.observation.map.tiles.get(&at)?;
        if seen.tile.has_road() {
            return Some(0);
        }
        if self.is_foreign(at) {
            return None;
        }
        let underway = self.underway.get(&at).copied();
        underway.or_else(|| Some(lay(at)?.saturating_add(ROUND_TO_REACH_THE_NEXT_HEX)))
    }

    fn is_foreign(&self, at: Hex) -> bool {
        let seen = self.observation.map.tiles.get(&at);
        !self.own.contains(&at) && seen.is_some_and(|seen| seen.foreign_owner.is_some())
    }

    fn may_cross(&self, one: Hex, other: Hex) -> bool {
        [(one, other), (other, one)].into_iter().all(|(from, to)| {
            !self.is_foreign(from)
                || [(from, to), (from, from)]
                    .iter()
                    .any(|step| self.granted.contains(step))
        })
    }

    fn cheapest_ways(
        &self,
        capital: Hex,
        lay: impl Fn(Hex) -> Option<u16>,
    ) -> BTreeMap<Hex, (Labor, Hex)> {
        let start = Labor {
            rounds: 0,
            steps: 0,
        };
        let mut best = BTreeMap::new();
        let mut open = BinaryHeap::from([Reverse((start, capital, capital))]);
        while let Some(Reverse((labor, at, from))) = open.pop() {
            if best.contains_key(&at) {
                continue;
            }
            best.insert(at, (labor, from));
            for next in self.observation.map.size.neighbors(at) {
                if !best.contains_key(&next)
                    && self.may_cross(at, next)
                    && let Some(rounds) = self.rounds_to_pave(next, &lay)
                {
                    let onward = Labor {
                        rounds: labor.rounds.saturating_add(rounds),
                        steps: labor.steps.saturating_add(1),
                    };
                    open.push(Reverse((onward, next, at)));
                }
            }
        }
        best
    }
}

impl Observation {
    pub fn road_ways(&self, book: &Rulebook, effects: &Effects) -> Option<RoadWays<'_>> {
        let capital = self.cities.first()?.at;
        let road = book.road()?;
        let lay = |at| {
            let tile = self.map.tiles.get(&at)?.tile;
            let (_, rounds) = book.improve(tile, road, effects).ok()?;
            Some(rounds)
        };
        let survey = Survey::new(self, road);
        Some(RoadWays {
            observation: self,
            capital,
            ways: survey.cheapest_ways(capital, lay),
            survey,
        })
    }
}

impl RoadWays<'_> {
    pub fn from_new_city(&self, at: Hex) -> Option<RoadWay> {
        let beside = self.observation.map.size.neighbors(at);
        let joined = beside.filter(|&next| self.survey.may_cross(at, next));
        let mut way = joined
            .filter_map(|next| self.from(next))
            .min_by_key(|way| (way.rounds, way.path.len()))?;
        way.path.insert(0, at);
        Some(way)
    }

    pub fn from(&self, city: Hex) -> Option<RoadWay> {
        let (labor, _) = self.ways.get(&city)?;
        let mut path = vec![city];
        let mut at = city;
        while at != self.capital {
            (_, at) = self.ways[&at];
            path.push(at);
        }
        let is_unpaved = |at: &Hex| !self.observation.map.tiles[at].tile.has_road();
        Some(RoadWay {
            unpaved: path.iter().copied().filter(is_unpaved).collect(),
            path,
            rounds: labor.rounds,
        })
    }
}
