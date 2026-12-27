use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use sim::{CityView, Hex, Improvement, Order, Product, ProductKind, Quantity, UnitKind, Unlocked};

use crate::outlook::{FOOD, HORIZON, Job, Outlook, PRODUCTION, SCIENCE, price};
use crate::trace::{Candidate, Decision, Goal, Points, ranked, resume_plan};
use crate::{Memory, Turn};

const OPENING_JOBS: usize = 3;

#[derive(Default)]
struct Worth {
    yields: Points,
    buildings: Points,
    openings: Vec<Vec<Job>>,
}

pub(crate) fn is_soldier(product: ProductKind) -> bool {
    matches!(product, ProductKind::Unit(kind) if !kind.same_slot(UnitKind::Settler))
}

impl Outlook<'_> {
    fn technology_worth(&self, technology: &str) -> Worth {
        let seen = self.observation;
        let mut with = self.effects().clone();
        if with
            .acquire(self.book.content(), technology, None, seen.round)
            .is_err()
        {
            return Worth::default();
        }
        let yields: Points = seen
            .cities
            .iter()
            .map(|city| {
                let land = self.land(city);
                let before = self.next_size(city, self.effects(), &land);
                let after = self.next_size(city, &with, &land);
                let mood = self.mood_gain(
                    self.next_mood(city, self.effects(), before),
                    self.next_mood(city, &with, after),
                );
                self.worth(after) - self.worth(before) + mood
            })
            .sum();
        let mut buildings = 0;
        let mut openings = Vec::new();
        for unlocked in self.book.unlocks(technology) {
            match unlocked {
                Unlocked::Building(id) => {
                    let cost = self.book.product(id).and_then(|product| product.cost);
                    let cost = cost.map_or(0, |cost| price(cost, PRODUCTION));
                    buildings += seen
                        .cities
                        .iter()
                        .map(|city| (self.building_gain(city, &with, id) * HORIZON - cost).max(0))
                        .sum::<Points>();
                }
                Unlocked::Improvement(road) if self.book.is_road(road) => {
                    buildings += self.gain_from_every_road(&with) * HORIZON;
                }
                Unlocked::Improvement(improvement) => {
                    let mut opening = self.jobs(&with);
                    opening.retain(|job| job.improvement == improvement);
                    openings.push(opening);
                }
            }
        }
        Worth {
            yields: yields * HORIZON,
            buildings,
            openings,
        }
    }

    fn opening_gain(&self, opening: &[Job], best: &mut BTreeMap<Hex, Points>) -> Points {
        let mut gains: Vec<_> = opening
            .iter()
            .map(|job| {
                let best = best.entry(job.at).or_default();
                let gain = (job.gain - *best).max(0);
                *best += gain;
                gain
            })
            .collect();
        gains.sort_by_key(|gain| Reverse(*gain));
        gains.truncate(OPENING_JOBS * self.observation.cities.len());
        gains.iter().sum()
    }

    fn product_worth(
        &self,
        memory: &Memory,
        city: &CityView,
        product: Product,
    ) -> (Points, Points) {
        let paid = city.progress.get(product.id).copied().unwrap_or_default();
        let left = |cost: Quantity| price(cost - paid, PRODUCTION);
        match (product.kind, product.cost) {
            (ProductKind::Building, Some(cost)) => {
                let gain = self.building_gain(city, self.effects(), product.id);
                (gain * HORIZON, left(cost))
            }
            (ProductKind::Unit(UnitKind::Settler), Some(cost)) => {
                let is_this_one = city.queue.first().is_some_and(|id| id == product.id);
                let others = self.expected(UnitKind::Settler) - usize::from(is_this_one);
                let gain = self.settler_gain(city.at, memory, others);
                let regrowth = price(city.food_to_grow, FOOD);
                let share_kept = Points::from(100 - city.discontent.slowdown);
                let training = left(cost) * 100 / share_kept;
                (gain.unwrap_or_default() * HORIZON, training + regrowth)
            }
            (ProductKind::Unit(_), Some(cost)) => {
                (self.worker_gain(self.effects()) * HORIZON, left(cost))
            }
            (_, _) => {
                let land = self.land(city);
                let usual = self.forecast(city, city.population, self.effects(), &land);
                let spent = price(usual.total.production, PRODUCTION);
                let before = usual.total;
                let after = self.book.convert(usual, product.id).total;
                let mood = self.mood_gain(
                    self.next_mood(city, self.effects(), before),
                    self.next_mood(city, self.effects(), after),
                );
                (self.worth(after) - self.worth(before) + mood, spent)
            }
        }
    }

    fn worth_finishing(&self, memory: &Memory, city: &CityView) -> bool {
        let Some(product) = city.queue.first().and_then(|id| self.book.product(id)) else {
            return false;
        };
        match product.kind {
            ProductKind::Building => true,
            ProductKind::Unit(UnitKind::Settler) if city.discontent.slowdown > 0 => false,
            ProductKind::Unit(UnitKind::Settler) => {
                let others = self.expected(UnitKind::Settler) - 1;
                self.book
                    .products(city, self.effects())
                    .any(|legal| legal.id == product.id)
                    && self.settler_gain(city.at, memory, others).is_some()
            }
            ProductKind::Unit(_) => true,
            ProductKind::Process => false,
        }
    }
}

impl Turn<'_> {
    pub(crate) fn research(&mut self, outlook: &Outlook) -> Option<Decision> {
        let seen = outlook.observation;
        if seen.cities.is_empty() || !seen.research.queue.is_empty() {
            return None;
        }
        let unknown = || {
            outlook
                .book
                .technologies()
                .filter(|id| !outlook.effects().has(id))
        };
        let worths: BTreeMap<_, _> = unknown()
            .map(|id| (id.to_owned(), outlook.technology_worth(id)))
            .collect();
        let mut usual = BTreeMap::new();
        for job in outlook.jobs(outlook.effects()) {
            usual.entry(job.at).or_insert(job.gain);
        }
        let options = ranked(unknown().filter_map(|goal| {
            let path = outlook.book.research_path(goal, outlook.effects()).ok()?;
            let mut yields = 0;
            let mut unlocks = 0;
            let mut cost = 0;
            let mut best = usual.clone();
            for id in &path {
                let worth = &worths[id];
                yields += worth.yields;
                unlocks += worth.buildings;
                for opening in &worth.openings {
                    unlocks += outlook.opening_gain(opening, &mut best) * HORIZON;
                }
                let full = outlook
                    .book
                    .research_cost(id, seen.cities.len(), &seen.discoveries)?;
                let paid = seen.research.progress.get(id).copied().unwrap_or_default();
                cost += price(full - paid, SCIENCE);
            }
            Some(Candidate {
                item: goal,
                score: (yields + unlocks + 1) * 1000 / cost,
                factors: [("yields", yields), ("unlocks", unlocks), ("cost", cost)],
            })
        }));
        let goal = options.first()?.item;
        let queue = outlook.book.research_path(goal, outlook.effects()).ok()?;
        Some(Decision::new(
            Goal::Research,
            Order::SetResearch { queue },
            &options,
        ))
    }

    pub(crate) fn produce(&mut self, outlook: &Outlook) -> Option<Decision> {
        let seen = outlook.observation;
        for city in &seen.cities {
            if !self.finished_cities.insert(city.city) {
                continue;
            }
            if outlook.worth_finishing(self.memory, city) {
                continue;
            }
            let products = outlook.book.products(city, outlook.effects());
            let products = products
                .filter(|&product| !is_soldier(product.kind) && outlook.could_keep(city, product));
            let options = ranked(products.map(|product| {
                let (gain, cost) = outlook.product_worth(self.memory, city, product);
                Candidate {
                    item: product.id,
                    score: gain * 100 / cost,
                    factors: [("gain", gain), ("cost", cost)],
                }
            }));
            let Some(best) = options.first().map(|option| option.item.to_owned()) else {
                continue;
            };
            if city.queue.first() != Some(&best) {
                let order = Order::SetProduction {
                    city: city.city,
                    queue: vec![best],
                };
                return Some(Decision::new(Goal::Produce, order, &options));
            }
        }
        None
    }

    pub(crate) fn improve(&mut self, outlook: &Outlook) -> Option<Decision> {
        let workers = self.waiting(outlook.observation, &[UnitKind::Worker]);
        if workers.is_empty() {
            return None;
        }
        let jobs = outlook.jobs(outlook.effects());
        let roads = outlook.road_plans(outlook.effects());
        for unit in workers {
            let journeys = self.memory.journeys(&outlook.observation.map, unit);
            let mut taken =
                self.memory
                    .errands(outlook.observation, UnitKind::Worker, Some(unit.id));
            taken.extend(
                outlook
                    .observation
                    .projects
                    .iter()
                    .map(|project| project.at),
            );
            let nearest = |hexes: &[Hex]| {
                let free = hexes.iter().filter(|at| !taken.contains(at));
                free.filter_map(|&at| Some((journeys.turns(at)?, at))).min()
            };
            let rate = |hexes: &[Hex], improvement, rounds: u16, gain| {
                let (turns, at) = nearest(hexes)?;
                let (turns, rounds) = (Points::from(turns), Points::from(rounds));
                Some(Candidate {
                    item: Site { at, improvement },
                    score: gain * 100 / (turns + rounds),
                    factors: [("yields", gain), ("turns", turns), ("rounds", rounds)],
                })
            };
            let land = jobs
                .iter()
                .filter_map(|job| rate(&[job.at], job.improvement, job.rounds, job.gain));
            let paving = roads
                .iter()
                .filter_map(|plan| rate(&plan.missing, plan.road, plan.rounds, plan.gain));
            let mut options = ranked(land.chain(paving));
            let mut listed = BTreeSet::new();
            options.retain(|option| listed.insert(option.item));
            let intended = self.memory.errands.get(&unit.id);
            let continued = resume_plan(&mut options, |site| Some(&site.at) == intended);
            let Some(best) = options.first().map(|option| option.item) else {
                self.memory.errands.remove(&unit.id);
                self.finished_units.insert(unit.id);
                continue;
            };
            let order = if best.at == unit.at {
                self.memory.errands.remove(&unit.id);
                Some(Order::Improve {
                    worker: unit.id,
                    improvement: best.improvement,
                })
            } else {
                self.memory.errands.insert(unit.id, best.at);
                self.march(outlook.observation, unit, &journeys, best.at)
            };
            match order {
                Some(order) => {
                    let decision = Decision::new(Goal::Improve, order, &options);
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
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Site {
    at: Hex,
    improvement: Improvement,
}

impl fmt::Display for Site {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        write!(formatter, "{} at {}", self.improvement.id(), self.at)
    }
}
