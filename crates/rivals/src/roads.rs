use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use sim::{CityView, Connection, Effects, Hex, Improvement, Observation};

use crate::outlook::{Outlook, worth};
use crate::trace::Points;

const ROUND_TO_REACH_THE_NEXT_HEX: u16 = 1;
const CONTENT_CITIZEN: Points = 3_000;

pub(crate) struct RoadPlan {
    pub(crate) road: Improvement,
    pub(crate) missing: Vec<Hex>,
    pub(crate) rounds: u16,
    pub(crate) gain: Points,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Labor {
    rounds: u16,
    steps: u16,
}

fn standing(city: &CityView) -> Points {
    let unhappy = match city.connection {
        Connection::Isolated { unhappy, .. } => unhappy,
        Connection::Connected(_) => 0,
    };
    worth(city.output) - Points::from(unhappy) * CONTENT_CITIZEN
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

impl Outlook<'_> {
    pub(crate) fn road_plans(&self, effects: &Effects) -> Vec<RoadPlan> {
        let cities = &self.observation.cities;
        let mut isolated = cities
            .iter()
            .filter(|city| city.connection.is_isolated())
            .peekable();
        let road = self.book.improvements().find(|&it| self.book.is_road(it));
        let (Some(road), Some(_)) = (road, isolated.peek()) else {
            return Vec::new();
        };
        let lay = |at| {
            let (_, rounds) = self.book.improve(self.tile(at)?, road, effects).ok()?;
            Some(rounds)
        };
        let survey = Survey::new(self.observation, road);
        let ways = survey.cheapest_ways(cities[0].at, lay);
        isolated
            .filter_map(|city| {
                let (labor, _) = ways.get(&city.at)?;
                let mut unpaved = Vec::new();
                let mut at = city.at;
                while at != cities[0].at {
                    if !self.tile(at)?.has_road() {
                        unpaved.push(at);
                    }
                    (_, at) = ways[&at];
                }
                Some(RoadPlan {
                    road,
                    rounds: labor.rounds,
                    gain: self.gain_from_roads(&unpaved),
                    missing: unpaved
                        .into_iter()
                        .filter(|at| !survey.underway.contains_key(at))
                        .collect(),
                })
            })
            .collect()
    }

    fn gain_from_roads(&self, hexes: &[Hex]) -> Points {
        let joined = self.observation.preview_roads(self.book, hexes);
        joined
            .iter()
            .filter_map(|after| {
                let mut cities = self.observation.cities.iter();
                let before = cities.find(|city| city.city == after.city)?;
                Some(standing(after) - standing(before))
            })
            .sum()
    }

    pub(crate) fn gain_from_every_road(&self, effects: &Effects) -> Points {
        let plans = self.road_plans(effects);
        let hexes: BTreeSet<_> = plans.into_iter().flat_map(|plan| plan.missing).collect();
        if hexes.is_empty() {
            return 0;
        }
        self.gain_from_roads(&hexes.into_iter().collect::<Vec<_>>())
    }
}
