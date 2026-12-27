use sim::{
    Circumstances, CityView, Effects, Observation, Output, PerCitizen, Rulebook, Situation, Tally,
};

use crate::outlook::{NewCity, Outlook};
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
        self.made_by_one() * more_happy * share / PERCENT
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
        })
    }

    pub(crate) fn take_stock(&mut self) {
        let Some(mut morale) = self.morale.take() else {
            return;
        };
        for city in &self.observation.cities {
            let output = self.next_size(city, self.effects(), &self.land(city));
            let about = self.circumstances(city, city.population + 1, output);
            let tally = self.book.tally(self.effects(), &about, &morale.expected);
            morale.empire = morale.empire.plus(tally);
            morale.everything_made += self.worth(output);
            morale.citizens += city.population + 1;
        }
        self.morale = Some(morale);
    }

    fn circumstances(&self, city: &CityView, population: u32, output: Output) -> Circumstances {
        let seen = self.observation;
        let now = city.circumstances(self.book, seen.round, seen.is_capital(city.city));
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

    pub(crate) fn gain_from_a_luxury_in(&self, home: &CityView) -> Points {
        if self.morale.is_none() {
            return 0;
        }
        let cities = self.observation.cities.iter().filter(|city| {
            city.city == home.city
                || !home.connection.is_isolated() && !city.connection.is_isolated()
        });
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
