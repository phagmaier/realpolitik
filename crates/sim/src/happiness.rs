use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::content::{Expectations, Stat};
use crate::passage::CITIZENS_PER_UNHAPPY;
use crate::{
    CityView, Effects, FOOD_PER_CITIZEN, Observation, Output, ProductKind, Quantity, Resource,
    Rulebook, Situation, Stocks, UnitKind,
};

pub const BALANCED_SCORE: u32 = 50;
pub const LOW_SCORE: u32 = 35;
const FULL_SCORE: u32 = 100;
const FIRST_ROUND: u32 = 1;
const CAPITAL: &str = "capital";
const MOST_PER_CITIZEN: Quantity = Quantity(100_000_000_000_000);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cause {
    Starvation,
    Isolation,
    Distress,
    Poverty,
    Illiteracy,
    Boredom,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PerCitizen {
    pub basics: Quantity,
    pub gold: Quantity,
    pub science: Quantity,
    pub culture: Quantity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Census {
    pub round: u32,
    pub median: PerCitizen,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Mood {
    pub happy: u32,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub comforts: BTreeMap<String, u32>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub unhappy: BTreeMap<Cause, u32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Discontent {
    pub slowdown: u32,
    pub yield_loss: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Happiness {
    pub score: u32,
    pub happy: u32,
    pub unhappy: u32,
    pub expected: PerCitizen,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Circumstances {
    pub situation: Situation,
    pub is_capital: bool,
    pub is_isolated: bool,
    pub output: Output,
    pub luxuries: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub happy: u32,
    pub unhappy: u32,
}

pub fn score(happy: u32, unhappy: u32) -> u32 {
    let ratio = (u64::from(happy) * 100).checked_div(u64::from(unhappy));
    ratio.map_or(FULL_SCORE, |ratio| ratio.min(200) as u32 / 2)
}

impl Cause {
    pub const ALL: [Self; 6] = [
        Self::Starvation,
        Self::Isolation,
        Self::Distress,
        Self::Poverty,
        Self::Illiteracy,
        Self::Boredom,
    ];
}

impl PerCitizen {
    pub fn of(&self, need: Cause) -> Option<Quantity> {
        match need {
            Cause::Distress => Some(self.basics),
            Cause::Poverty => Some(self.gold),
            Cause::Illiteracy => Some(self.science),
            Cause::Boredom => Some(self.culture),
            Cause::Starvation | Cause::Isolation => None,
        }
    }

    fn map(self, change: impl Fn(Quantity) -> Quantity) -> Self {
        Self {
            basics: change(self.basics),
            gold: change(self.gold),
            science: change(self.science),
            culture: change(self.culture),
        }
    }

    fn is_possible(&self) -> bool {
        [self.basics, self.gold, self.science, self.culture]
            .iter()
            .all(|share| (Quantity::ZERO..=MOST_PER_CITIZEN).contains(share))
    }
}

impl Output {
    pub fn answering(&self, need: Cause) -> Option<Quantity> {
        self.basics().of(need)
    }

    fn basics(&self) -> PerCitizen {
        PerCitizen {
            basics: self.food + self.production,
            gold: self.gold,
            science: self.science,
            culture: self.culture,
        }
    }

    fn shared_by(&self, population: u32) -> PerCitizen {
        self.basics()
            .map(|made| Quantity(made.0.max(0) / i128::from(population.max(1))))
    }
}

impl Census {
    pub(crate) fn take(
        round: u32,
        smallest: u32,
        cities: impl Iterator<Item = (u32, Output)>,
    ) -> Self {
        let counted: Vec<_> = cities
            .filter(|&(population, _)| population >= smallest)
            .map(|(population, output)| output.shared_by(population))
            .collect();
        let median = |share: fn(&PerCitizen) -> Quantity| {
            let mut shares: Vec<_> = counted.iter().map(share).collect();
            shares.sort();
            let middle = shares.len().saturating_sub(1) / 2;
            shares.get(middle).copied().unwrap_or_default()
        };
        Self {
            round,
            median: PerCitizen {
                basics: median(|share| share.basics),
                gold: median(|share| share.gold),
                science: median(|share| share.science),
                culture: median(|share| share.culture),
            },
        }
    }
}

impl Mood {
    pub fn unhappy(&self) -> u32 {
        self.unhappy.values().sum()
    }

    pub fn tally(&self) -> Tally {
        Tally {
            happy: self.happy,
            unhappy: self.unhappy(),
        }
    }
}

impl Tally {
    pub fn plus(self, other: Self) -> Self {
        Self {
            happy: self.happy + other.happy,
            unhappy: self.unhappy + other.unhappy,
        }
    }

    pub fn minus(self, other: Self) -> Self {
        Self {
            happy: self.happy - other.happy,
            unhappy: self.unhappy - other.unhappy,
        }
    }
}

impl Happiness {
    pub(crate) fn of(tallies: impl Iterator<Item = Tally>, expected: PerCitizen) -> Self {
        let Tally { happy, unhappy } = tallies.fold(Tally::default(), Tally::plus);
        Self {
            score: score(happy, unhappy),
            happy,
            unhappy,
            expected,
        }
    }

    pub fn surplus(&self) -> u32 {
        self.happy.saturating_sub(self.unhappy)
    }

    pub fn needed(&self, need: Cause, population: u32) -> Option<Quantity> {
        let each = self.expected.of(need)?;
        Some(Quantity(each.0 * i128::from(population)))
    }
}

impl Discontent {
    pub fn is_none(&self) -> bool {
        *self == Self::default()
    }

    fn slowed(&self, each_turn: Quantity) -> Quantity {
        self.kept(each_turn, 0)
    }

    pub(crate) fn kept(&self, each_turn: Quantity, percent_more: u32) -> Quantity {
        if each_turn <= Quantity::ZERO {
            return each_turn;
        }
        let percent = 100 + i128::from(percent_more) - i128::from(self.slowdown);
        Quantity(each_turn.0 * percent / 100)
    }

    pub(crate) fn on_work(&self, production: Quantity, product: ProductKind) -> Quantity {
        match product {
            ProductKind::Unit(UnitKind::Settler) => self.slowed(production),
            _ => production,
        }
    }
}

fn hungry(output: Output, population: u32) -> u32 {
    let missing = FOOD_PER_CITIZEN * 100 * i64::from(population);
    let missing = (i128::from(missing) - output.food.0).max(0);
    let share = i128::from(FOOD_PER_CITIZEN) * 100;
    ((missing + share - 1) / share).min(population.into()) as u32
}

fn left_wanting(made: Quantity, expected: Quantity, population: u32) -> u32 {
    if expected <= Quantity::ZERO {
        return 0;
    }
    let content = made.0.max(0) / expected.0;
    population - content.min(population.into()) as u32
}

impl Rulebook {
    pub(crate) fn expectations(&self) -> Option<&Expectations> {
        self.content.expectations.as_ref()
    }

    pub fn citizens_counted(&self) -> Option<u32> {
        self.expectations()
            .map(|rules| rules.smallest_city.get().into())
    }

    pub fn rounds_between_censuses(&self) -> Option<u32> {
        let rules = self.expectations()?;
        Some(rules.rounds_between_censuses.get().into())
    }

    pub fn has_happiness(&self, effects: &Effects) -> bool {
        self.expectations().is_some() && !self.is_city_state(effects)
    }

    pub fn percent_expected(&self, cities: usize) -> Option<i128> {
        let rules = self.expectations()?;
        let more = i128::from(rules.percent_per_city) * cities.saturating_sub(1) as i128;
        Some(i128::from(rules.percent_of_median) + more)
    }

    pub fn expected(&self, census: Option<&Census>, cities: usize) -> PerCitizen {
        let (Some(percent), Some(census)) = (self.percent_expected(cities), census) else {
            return PerCitizen::default();
        };
        census.median.map(|share| Quantity(share.0 * percent / 100))
    }

    pub fn discontent(&self, score: u32) -> Discontent {
        let Some(rules) = self.expectations().filter(|_| score < BALANCED_SCORE) else {
            return Discontent::default();
        };
        let slowdown = u32::from(rules.slowdown_per_point) * (BALANCED_SCORE - score);
        let is_low = score <= LOW_SCORE;
        Discontent {
            slowdown: slowdown.min(rules.most_slowdown.into()),
            yield_loss: if is_low { rules.yield_loss.into() } else { 0 },
        }
    }

    pub(crate) fn luxuries<'a>(
        &'a self,
        resources: &'a Stocks,
    ) -> impl Iterator<Item = Resource> + 'a {
        let held = resources.iter().filter(|(_, stock)| stock.supply > 0);
        let held = held.map(|(&resource, _)| resource);
        held.filter(|&it| self.is_luxury(it))
    }

    fn unhappy(
        &self,
        effects: &Effects,
        about: &Circumstances,
        expected: &PerCitizen,
    ) -> [u32; Cause::ALL.len()] {
        let population = about.situation.population;
        let mut eased = [0; Cause::ALL.len()];
        for (_, stat, amount) in effects.stats(&self.content, about.situation) {
            if let Stat::Ease(cause) = stat {
                eased[cause as usize] += amount;
            }
        }
        let made = self.before_upkeep(effects, about.situation.city, about.output);
        let mut left = population;
        Cause::ALL.map(|cause| {
            let suffering = match cause {
                Cause::Starvation => hungry(made, population),
                Cause::Isolation if about.is_isolated => population / CITIZENS_PER_UNHAPPY,
                Cause::Isolation => 0,
                need => {
                    let made = made.answering(need).unwrap_or_default();
                    let expected = expected.of(need).unwrap_or_default();
                    left_wanting(made, expected, population)
                }
            };
            let suffering = suffering.saturating_sub(eased[cause as usize]).min(left);
            left -= suffering;
            suffering
        })
    }

    fn comforts<'a>(
        &'a self,
        effects: &'a Effects,
        about: &Circumstances,
    ) -> impl Iterator<Item = (&'a str, u32)> {
        let is_capital = about.is_capital;
        let capital = self.expectations().filter(|_| is_capital);
        let capital = capital.map(|rules| (CAPITAL, u32::from(rules.happy_in_capital)));
        let stats = effects.stats(&self.content, about.situation);
        let stats = stats.filter_map(|(id, stat, amount)| match stat {
            Stat::Happiness => Some((id, amount)),
            Stat::Ease(_) | Stat::Growth => None,
        });
        capital.into_iter().chain(stats)
    }

    fn happy_per_luxury(&self) -> u32 {
        self.expectations()
            .map_or(0, |rules| rules.happy_per_luxury.into())
    }

    pub fn tally(&self, effects: &Effects, about: &Circumstances, expected: &PerCitizen) -> Tally {
        let unhappy = self.unhappy(effects, about, expected).iter().sum();
        let comforts = self.comforts(effects, about);
        let comforts: u32 = comforts.map(|(_, amount)| amount).sum();
        let comforts = comforts + about.luxuries * self.happy_per_luxury();
        Tally {
            happy: comforts.min(about.situation.population - unhappy),
            unhappy,
        }
    }

    pub(crate) fn mood(
        &self,
        effects: &Effects,
        about: &Circumstances,
        resources: &Stocks,
        expected: &PerCitizen,
    ) -> Mood {
        let unhappy = self.unhappy(effects, about, expected);
        let luxuries = self.luxuries(resources);
        let luxuries = luxuries.map(|it| (it.id(), self.happy_per_luxury()));
        let mut comforts = BTreeMap::new();
        let all = self.comforts(effects, about).chain(luxuries);
        for (id, amount) in all.filter(|&(_, amount)| amount > 0) {
            *comforts.entry(id.to_owned()).or_default() += amount;
        }
        let content = about.situation.population - unhappy.iter().sum::<u32>();
        Mood {
            happy: comforts.values().sum::<u32>().min(content),
            comforts,
            unhappy: Cause::ALL
                .into_iter()
                .zip(unhappy)
                .filter(|&(_, count)| count > 0)
                .collect(),
        }
    }

    pub(crate) fn check_census(&self, census: Option<&Census>, round: u32) -> Result<(), String> {
        let every = self
            .rounds_between_censuses()
            .filter(|_| round > FIRST_ROUND);
        let latest = every.map_or(0, |every| round - round % every);
        match census {
            None if latest == 0 => Ok(()),
            Some(census) if latest > 0 && census.round == latest && census.median.is_possible() => {
                Ok(())
            }
            _ => Err("invalid saved census".into()),
        }
    }
}

impl CityView {
    pub fn circumstances(&self, book: &Rulebook, round: u32, is_capital: bool) -> Circumstances {
        Circumstances {
            situation: self.situation(round),
            is_capital,
            is_isolated: self.connection.is_isolated(),
            output: self.full_output,
            luxuries: book.luxuries(&self.resources).count() as u32,
        }
    }
}

impl Observation {
    pub fn next_settlement(&self) -> u32 {
        self.round + 1
    }

    pub fn happiness_with(&self, changed: &[CityView]) -> Option<Happiness> {
        let expected = self.happiness?.expected;
        let is_changed = |city: &CityView| changed.iter().any(|other| other.city == city.city);
        let others = self.cities.iter().filter(|city| !is_changed(city));
        let moods = changed.iter().chain(others);
        let moods = moods.filter_map(|city| city.mood.as_ref());
        Some(Happiness::of(moods.map(Mood::tally), expected))
    }

    pub fn discontent(&self, book: &Rulebook) -> Discontent {
        self.happiness
            .map_or_else(Discontent::default, |it| book.discontent(it.score))
    }
}

#[cfg(test)]
mod tests {
    use super::score;

    #[test]
    fn the_score_follows_the_published_table() {
        let rows = [(25, 100), (12, 60), (10, 50), (7, 35), (3, 15)];
        for (happy, expected) in rows {
            assert_eq!(score(happy, 10), expected, "{happy} to 10");
        }
        assert_eq!(score(0, 0), 100);
        assert_eq!(score(0, 1), 0);
        assert_eq!(score(u32::MAX, 1), 100);
    }
}
