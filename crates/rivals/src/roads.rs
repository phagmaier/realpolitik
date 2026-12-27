use std::collections::BTreeSet;

use sim::{CityView, Connection, Effects, Hex, Improvement};

use crate::outlook::{Outlook, worth};
use crate::trace::Points;

const CONTENT_CITIZEN: Points = 4_500;
const UNHAPPY_SOON_AFTER_FOUNDING: u32 = 1;

pub(crate) struct RoadPlan {
    pub(crate) road: Improvement,
    pub(crate) missing: Vec<Hex>,
    pub(crate) rounds: u16,
    pub(crate) gain: Points,
}

fn standing(city: &CityView) -> Points {
    let unhappy = match city.connection {
        Connection::Isolated { unhappy, .. } => unhappy.max(UNHAPPY_SOON_AFTER_FOUNDING),
        Connection::Connected(_) => 0,
    };
    worth(city.output) - Points::from(unhappy) * CONTENT_CITIZEN
}

impl Outlook<'_> {
    pub(crate) fn road_plans(&self, effects: &Effects) -> Vec<RoadPlan> {
        let cities = self.observation.cities.iter();
        let mut isolated = cities
            .filter(|city| city.connection.is_isolated())
            .peekable();
        let (Some(road), Some(_)) = (self.book.road(), isolated.peek()) else {
            return Vec::new();
        };
        let Some(ways) = self.observation.road_ways(self.book, effects) else {
            return Vec::new();
        };
        let projects = self.observation.projects.iter();
        let underway: BTreeSet<_> = projects
            .filter(|project| project.improvement == road)
            .map(|project| project.at)
            .collect();
        isolated
            .filter_map(|city| {
                let way = ways.from(city.at)?;
                Some(RoadPlan {
                    road,
                    rounds: way.rounds,
                    gain: self.gain_from_roads(&way.unpaved),
                    missing: way
                        .unpaved
                        .into_iter()
                        .filter(|at| !underway.contains(at))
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
