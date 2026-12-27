use std::collections::BTreeSet;

use sim::{Effects, Hex, Improvement, Tally};

use crate::outlook::Outlook;
use crate::trace::Points;

pub(crate) struct RoadPlan {
    pub(crate) road: Improvement,
    pub(crate) missing: Vec<Hex>,
    pub(crate) rounds: u16,
    pub(crate) gain: Points,
}

struct Joined {
    gain: Points,
    costs_each_turn: Points,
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
                let joined = self.joined_by(&way.unpaved);
                self.finances
                    .bears(joined.costs_each_turn)
                    .then(|| RoadPlan {
                        road,
                        rounds: way.rounds,
                        gain: joined.gain,
                        missing: way
                            .unpaved
                            .into_iter()
                            .filter(|at| !underway.contains(at))
                            .collect(),
                    })
            })
            .collect()
    }

    fn joined_by(&self, hexes: &[Hex]) -> Joined {
        let upkeep = self.upkeep_of_road(hexes.len());
        let mut joined = Joined {
            gain: -upkeep * self.gold,
            costs_each_turn: upkeep,
        };
        let mut moods = [Tally::default(); 2];
        for after in self.observation.preview_roads(self.book, hexes) {
            let mut cities = self.observation.cities.iter();
            if let Some(before) = cities.find(|city| city.city == after.city) {
                joined.gain += self.worth(after.full_output) - self.worth(before.full_output);
                let arrives = |wish: &sim::Occasion| {
                    let stock = after.resources.get(&wish.luxury);
                    stock.is_some_and(|stock| stock.supply > 0)
                };
                if before.wish.as_ref().is_some_and(arrives) {
                    joined.gain += self.gain_from_a_celebration(&after);
                }
                let gold = after.full_output.gold - before.full_output.gold;
                joined.costs_each_turn -= gold.hundredths();
                for (mood, city) in moods.iter_mut().zip([before, &after]) {
                    *mood = mood.plus(self.mood_a_road_serves(city));
                }
            }
        }
        let [before, after] = moods;
        joined.gain += self.gain_from_a_road(before, after);
        joined
    }

    pub(crate) fn gain_from_every_road(&self, effects: &Effects) -> Points {
        let plans = self.road_plans(effects);
        let hexes: BTreeSet<_> = plans.into_iter().flat_map(|plan| plan.missing).collect();
        if hexes.is_empty() {
            return 0;
        }
        self.joined_by(&hexes.into_iter().collect::<Vec<_>>()).gain
    }
}
