use serde::{Deserialize, Serialize};

use crate::{Effects, Happiness, Observation, Rulebook};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Meter {
    points: u32,
    ages: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct GoldenAge {
    pub points: u32,
    pub cost: u64,
    pub each_turn: u32,
    pub turns_left: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct AgeReport {
    pub added: u32,
    pub points: u32,
    pub cost: u64,
    pub turns_left: u32,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub began: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub ended: bool,
}

pub(crate) struct Resolved {
    pub(crate) report: AgeReport,
    pub(crate) workers: u32,
}

impl GoldenAge {
    pub fn turns_to_next(&self) -> Option<u64> {
        let missing = self.cost.saturating_sub(self.points.into());
        let turns = missing.div_ceil(u64::from(self.each_turn.max(1))).max(1);
        (self.each_turn > 0).then_some(turns)
    }
}

impl Rulebook {
    pub fn rounds_in_a_golden_age(&self) -> Option<u32> {
        let (_, age) = self.content.golden_age.as_ref()?;
        Some(age.length())
    }

    pub fn golden_age_id(&self) -> Option<&str> {
        let (id, _) = self.content.golden_age.as_ref()?;
        Some(id)
    }

    pub fn percent_per_city_for_a_golden_age(&self) -> Option<u16> {
        let (_, age) = self.content.golden_age.as_ref()?;
        Some(age.cost?.percent_per_city)
    }

    pub(crate) fn cost_of_a_golden_age(&self, earlier: u32, cities: usize) -> Option<u64> {
        let (_, age) = self.content.golden_age.as_ref()?;
        let cost = age.cost?;
        let base =
            u64::from(cost.first.get()) + u64::from(cost.more_each_time) * u64::from(earlier);
        let percent = u64::from(cost.percent_per_city) * cities.saturating_sub(1) as u64;
        Some(base.saturating_mul(100 + percent) / 100)
    }
}

impl Observation {
    pub fn outside_a_golden_age(&self, book: &Rulebook) -> Option<Self> {
        let next = self.next_settlement();
        if self.effects.golden_settlements_left(&book.content, next) == 0 {
            return None;
        }
        let effects = self.effects.outside_golden_ages(&book.content);
        let cities = self.all_recounted(book, &effects, self.cities.clone());
        Some(Self {
            happiness: self.happiness_with(&cities),
            effects,
            cities,
            ..self.clone()
        })
    }
}

impl Meter {
    pub(crate) fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    pub(crate) fn view(
        &self,
        book: &Rulebook,
        effects: &Effects,
        happiness: Option<&Happiness>,
        cities: usize,
        round: u32,
    ) -> Option<GoldenAge> {
        let happiness = happiness?;
        Some(GoldenAge {
            points: self.points,
            cost: book.cost_of_a_golden_age(self.ages, cities)?,
            each_turn: happiness.surplus(),
            turns_left: effects.golden_settlements_left(&book.content, round + 1),
        })
    }

    pub(crate) fn settle(
        &mut self,
        book: &Rulebook,
        effects: &mut Effects,
        happiness: Option<&Happiness>,
        cities: usize,
        round: u32,
    ) -> Option<Resolved> {
        let added = happiness?.surplus();
        let cost = book.cost_of_a_golden_age(self.ages, cities)?;
        let was_golden = effects.golden_settlements_left(&book.content, round) > 0;
        let points = u64::from(self.points) + u64::from(added);
        let began = points >= cost;
        let mut workers = 0;
        let left = if began {
            let id = book.golden_age_id()?;
            self.ages += 1;
            workers = effects
                .acquire(&book.content, id, None, round + 1)
                .expect("a validated golden age");
            points - cost
        } else {
            points
        };
        self.points = left.min(u32::MAX.into()) as u32;
        let turns_left = effects.golden_settlements_left(&book.content, round + 1);
        let report = AgeReport {
            added,
            points: self.points,
            cost: book.cost_of_a_golden_age(self.ages, cities)?,
            turns_left,
            began,
            ended: was_golden && turns_left == 0,
        };
        Some(Resolved { report, workers })
    }

    pub(crate) fn check(
        &self,
        book: &Rulebook,
        effects: &Effects,
        round: u32,
    ) -> Result<(), &'static str> {
        let fills = book.has_happiness(effects) && book.cost_of_a_golden_age(0, 1).is_some();
        if !fills && !self.is_empty() {
            return Err("these rules fill no meter for it");
        }
        if self.ages > round {
            return Err("more golden ages than rounds");
        }
        let length = u64::from(book.rounds_in_a_golden_age().unwrap_or_default());
        let next = round.saturating_add(1);
        let left = effects.golden_settlements_left(&book.content, next);
        if u64::from(left) > length * u64::from(self.ages + 1) {
            return Err("it lasts too long");
        }
        Ok(())
    }
}
