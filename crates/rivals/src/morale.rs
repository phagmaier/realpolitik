use sim::{
    Circumstances, CityView, Effects, FOOD_PER_CITIZEN, Observation, Output, PerCitizen, Resource,
    Rulebook, Situation, Tally,
};

use crate::outlook::{FOOD, HORIZON, NewCity, Outlook};
use crate::trace::Points;

const PERCENT: Points = 100;
const SHORT_OF_BALANCE: Points = 200;
const BEYOND_BALANCE: Points = 50;
const FOR_AS_LONG_AS_A_ROAD_LASTS: Points = 400;
const SIZE_A_ROAD_SERVES: u32 = 6;
const FOUNDING_OUTLIVES_ITS_FIRST_YEARS: Points = 4;

pub(crate) struct Morale {
    expected: PerCitizen,
    expected_with_another_city: PerCitizen,
    empire: Tally,
    soon_unhappy: u32,
    everything_made: Points,
    citizens: u32,
    next_age: Option<NextAge>,
}

struct NextAge {
    cost: Points,
    worth: Points,
}

impl Morale {
    fn worth(&self, tally: Tally) -> Points {
        let unhappy = Points::from(tally.unhappy + self.soon_unhappy);
        let more_happy = Points::from(tally.happy) - unhappy;
        let share = if more_happy < 0 {
            SHORT_OF_BALANCE
        } else {
            BEYOND_BALANCE
        };
        let filling_the_meter = self
            .next_age
            .as_ref()
            .map_or(0, |age| age.worth * more_happy.max(0) / age.cost.max(1));
        self.made_by_one() * more_happy * share / PERCENT + filling_the_meter
    }

    fn made_by_one(&self) -> Points {
        self.everything_made / Points::from(self.citizens.max(1))
    }
}

impl Outlook<'_> {
    pub(crate) fn morale(observation: &Observation, book: &Rulebook) -> Option<Morale> {
        let expected = observation.happiness?.expected;
        let more = observation.cities.len() + 1;
        Some(Morale {
            expected,
            expected_with_another_city: book.expected(observation.census.as_ref(), more),
            empire: Tally::default(),
            soon_unhappy: observation.cities.len().max(1) as u32,
            everything_made: 0,
            citizens: 0,
            next_age: observation.golden_age.map(|age| NextAge {
                cost: age.cost.into(),
                worth: 0,
            }),
        })
    }

    pub(crate) fn take_stock(&mut self) {
        let Some(mut morale) = self.morale.take() else {
            return;
        };
        let content = self.book.content();
        let next = self.observation.next_settlement();
        let golden = self.effects().in_a_golden_age(content, next);
        let turns = Points::from(self.book.rounds_in_a_golden_age().unwrap_or_default());
        for city in &self.observation.cities {
            let land = self.land(city);
            let output = self.next_size(city, self.effects(), &land);
            let about = self.circumstances(city, city.population + 1, output);
            let tally = self.book.tally(self.effects(), &about, &morale.expected);
            morale.empire = morale.empire.plus(tally);
            morale.everything_made += self.worth(output);
            morale.citizens += city.population + 1;
            if let Some(age) = &mut morale.next_age {
                let in_it = self.next_size(city, &golden, &land);
                age.worth += (self.worth(in_it) - self.worth(output)) * turns;
            }
        }
        self.morale = Some(morale);
    }

    fn circumstances(&self, city: &CityView, population: u32, output: Output) -> Circumstances {
        let seen = self.observation;
        let now = city.circumstances(
            self.book,
            seen.next_settlement(),
            seen.is_capital(city.city),
        );
        Circumstances {
            situation: Situation {
                population,
                ..now.situation
            },
            output,
            ..now
        }
    }

    pub(crate) fn next_mood(&self, city: &CityView, effects: &Effects, output: Output) -> Tally {
        self.mood_with_luxuries(city, effects, output, 0)
    }

    pub(crate) fn mood_a_road_serves(&self, city: &CityView) -> Tally {
        if self.morale.is_none() {
            return Tally::default();
        }
        let population = SIZE_A_ROAD_SERVES.max(city.population + 1);
        let output = self.forecast(city, population, self.effects(), &self.land(city));
        let about = self.circumstances(city, population, output.total);
        let needs_met = PerCitizen::default();
        self.book.tally(self.effects(), &about, &needs_met)
    }

    fn mood_with_luxuries(
        &self,
        city: &CityView,
        effects: &Effects,
        output: Output,
        more: u32,
    ) -> Tally {
        let Some(morale) = &self.morale else {
            return Tally::default();
        };
        let mut about = self.circumstances(city, city.population + 1, output);
        about.luxuries += more;
        self.book.tally(effects, &about, &morale.expected)
    }

    pub(crate) fn mood_gain(&self, before: Tally, after: Tally) -> Points {
        let Some(morale) = self.morale.as_ref().filter(|_| before != after) else {
            return 0;
        };
        let changed = morale.empire.plus(after);
        let changed = Tally {
            happy: changed.happy.saturating_sub(before.happy),
            unhappy: changed.unhappy.saturating_sub(before.unhappy),
        };
        morale.worth(changed) - morale.worth(morale.empire)
    }

    pub(crate) fn gain_from_a_road(&self, before: Tally, after: Tally) -> Points {
        let Some(morale) = &self.morale else {
            return 0;
        };
        let more_happy = |tally: Tally| Points::from(tally.happy) - Points::from(tally.unhappy);
        let gained = more_happy(after) - more_happy(before);
        morale.made_by_one() * gained * FOR_AS_LONG_AS_A_ROAD_LASTS / PERCENT
    }

    fn cities_supplied_from<'b>(
        &'b self,
        home: &'b CityView,
    ) -> impl Iterator<Item = &'b CityView> {
        self.observation.cities.iter().filter(|city| {
            city.city == home.city
                || !home.connection.is_isolated() && !city.connection.is_isolated()
        })
    }

    pub(crate) fn gain_from_a_celebration(&self, city: &CityView) -> Points {
        let turns = self.book.rounds_in_a_celebration().unwrap_or_default();
        let percent = self
            .book
            .percent_faster_in_a_celebration(self.effects(), city);
        let eaten = Points::from(city.population) * Points::from(FOOD_PER_CITIZEN) * 100;
        let surplus = (city.full_output.food.hundredths() - eaten).max(0);
        surplus * FOOD * Points::from(percent) * Points::from(turns) / PERCENT / HORIZON
    }

    pub(crate) fn gain_from_a_wish<'b>(
        &self,
        luxury: Resource,
        cities: impl Iterator<Item = &'b CityView>,
    ) -> Points {
        let asks = |city: &&CityView| city.wish.is_some_and(|wish| wish.luxury == luxury);
        cities
            .filter(asks)
            .map(|city| self.gain_from_a_celebration(city))
            .sum()
    }

    pub(crate) fn gain_from_supplying(&self, luxury: Resource, home: &CityView) -> Points {
        self.gain_from_a_wish(luxury, self.cities_supplied_from(home))
    }

    pub(crate) fn gain_from_a_luxury_in(&self, home: &CityView) -> Points {
        if self.morale.is_none() {
            return 0;
        }
        let cities = self.cities_supplied_from(home);
        let (mut before, mut after) = (Tally::default(), Tally::default());
        for city in cities {
            let output = self.next_size(city, self.effects(), &self.land(city));
            before = before.plus(self.next_mood(city, self.effects(), output));
            after = after.plus(self.mood_with_luxuries(city, self.effects(), output, 1));
        }
        self.mood_gain(before, after)
    }

    pub(crate) fn mood_with_another_city(&self) -> Tally {
        let Some(morale) = &self.morale else {
            return Tally::default();
        };
        let cities = self.observation.cities.iter().map(|city| {
            let output = self.next_size(city, self.effects(), &self.land(city));
            let about = self.circumstances(city, city.population + 1, output);
            let expected = &morale.expected_with_another_city;
            self.book.tally(self.effects(), &about, expected)
        });
        cities.fold(Tally::default(), Tally::plus)
    }

    pub(crate) fn gain_from_founding(
        &self,
        others: Tally,
        city: &NewCity,
        luxuries: u32,
    ) -> Points {
        let Some(morale) = &self.morale else {
            return 0;
        };
        let is_capital = self.observation.cities.is_empty();
        let about = Circumstances {
            situation: city.situation,
            is_capital,
            is_isolated: !is_capital,
            output: city.output,
            luxuries,
        };
        let expected = &morale.expected_with_another_city;
        let new = self.book.tally(self.effects(), &about, expected);
        let gain = morale.worth(others.plus(new)) - morale.worth(morale.empire);
        gain / FOUNDING_OUTLIVES_ITS_FIRST_YEARS
    }
}
