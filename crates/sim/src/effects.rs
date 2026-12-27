use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::content::{Age, Amount, Condition, Content, Count, Effect, Kind, Source, Stat, Yield};
use crate::{Bill, CityId, Improvement, Quantity, Refusal, Yields};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Effects {
    state: State,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct State {
    acquired: BTreeMap<String, u32>,
    buildings: BTreeMap<CityId, BTreeSet<String>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    closed: BTreeMap<CityId, BTreeSet<String>>,
    grants_paid: BTreeSet<String>,
    workers: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Situation {
    pub city: CityId,
    pub round: u32,
    pub population: u32,
    pub connected: bool,
    pub celebrating: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Output {
    pub food: Quantity,
    pub production: Quantity,
    pub gold: Quantity,
    pub science: Quantity,
    pub culture: Quantity,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Ledger {
    pub total: Output,
    pub lines: Vec<LedgerLine>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LedgerLine {
    pub source: String,
    #[serde(rename = "yield")]
    pub of: Yield,
    pub amount: Amount<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<Yield>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub upkeep: bool,
}

impl Effects {
    pub(crate) fn of_city_state(id: &str) -> Self {
        let acquired = [(id.to_owned(), 1)].into();
        Self {
            state: State {
                acquired,
                ..State::default()
            },
        }
    }

    pub(crate) fn city_state<'a>(&'a self, content: &Content) -> Option<&'a str> {
        let mut held = self.state.acquired.keys();
        held.find(|id| content.city_state(id).is_some())
            .map(String::as_str)
    }

    pub fn load(content: &Content, text: &str) -> Result<Self, String> {
        let effects: Self = serde_json::from_str(text).map_err(|e| e.to_string())?;
        effects.validate(content)?;
        Ok(effects)
    }

    pub(crate) fn validate(&self, content: &Content) -> Result<(), String> {
        let state = &self.state;
        let check = |id: &str, field: &str, building: bool| {
            let entry = content
                .entries
                .get(id)
                .ok_or_else(|| format!("{field}: unknown source {id:?}"))?;
            if matches!(entry.source, Source::Building { .. }) != building
                || matches!(
                    entry.source,
                    Source::Training { .. }
                        | Source::Improvement { .. }
                        | Source::Road { .. }
                        | Source::Resource(_)
                        | Source::NaturalWonder { .. }
                        | Source::Ruins
                        | Source::Process
                        | Source::Connection
                        | Source::Upkeep(_)
                        | Source::Happiness(_)
                        | Source::Celebration(_)
                        | Source::Civilization(_)
                )
            {
                return Err(format!("{field}: wrong scope for {id:?}"));
            }
            if entry.worker_grant() != 0 && !state.grants_paid.contains(id) {
                return Err(format!("grants_paid: missing grant for {id:?}"));
            }
            Ok(())
        };
        for id in state.acquired.keys() {
            check(id, "acquired", false)?;
        }
        for buildings in state.buildings.values() {
            for id in buildings {
                check(id, "buildings", true)?;
            }
        }
        for (city, closed) in &state.closed {
            let stands = |id: &String| self.buildings(*city).contains(id);
            if closed.is_empty() || !closed.iter().all(|id| stands(id) && content.upkeep(id) > 0) {
                return Err(format!("closed: wrong buildings for city {}", city.0));
            }
        }
        let mut workers = 0;
        for id in &state.grants_paid {
            let count = content
                .entries
                .get(id)
                .map_or(0, |entry| entry.worker_grant());
            if count == 0 {
                return Err(format!("grants_paid: no grant for {id:?}"));
            }
            workers += count;
        }
        if workers != state.workers {
            return Err("workers: count disagrees with grants_paid".to_owned());
        }
        Ok(())
    }

    pub fn acquire(
        &mut self,
        content: &Content,
        id: &str,
        city: Option<CityId>,
        round: u32,
    ) -> Result<u32, String> {
        let entry = content
            .entries
            .get(id)
            .ok_or_else(|| format!("unknown source {id:?}"))?;
        match (&entry.source, city) {
            (Source::Building { .. }, Some(city)) => {
                self.state
                    .buildings
                    .entry(city)
                    .or_default()
                    .insert(id.to_owned());
            }
            (Source::Building { .. }, None) => return Err(format!("building {id:?} needs a city")),
            (
                Source::Training { .. }
                | Source::Improvement { .. }
                | Source::Road { .. }
                | Source::Resource(_)
                | Source::NaturalWonder { .. }
                | Source::Ruins
                | Source::Process
                | Source::Connection
                | Source::Upkeep(_)
                | Source::Happiness(_)
                | Source::Celebration(_)
                | Source::Civilization(_)
                | Source::CityState(_),
                _,
            ) => {
                return Err(format!("{id:?} cannot be acquired"));
            }
            (_, Some(_)) => return Err(format!("{id:?} is not a building")),
            (Source::GoldenAge(age), None) => {
                let earlier = self.state.acquired.get(id);
                let follows_on = earlier.map(|start| start.saturating_add(age.length()));
                let start = follows_on.map_or(round, |next| next.max(round));
                self.state.acquired.insert(id.to_owned(), start);
            }
            (_, None) => {
                self.state.acquired.insert(id.to_owned(), round);
            }
        }
        let count = entry.worker_grant();
        if count != 0 && !self.state.grants_paid.contains(id) {
            self.state.workers += count;
            self.state.grants_paid.insert(id.to_owned());
            return Ok(count);
        }
        Ok(0)
    }

    pub fn with_building(
        &self,
        content: &Content,
        id: &str,
        city: CityId,
        round: u32,
    ) -> Option<(Self, u32)> {
        let mut with = self.clone();
        let free_workers = with.acquire(content, id, Some(city), round).ok()?;
        Some((with, free_workers))
    }

    pub(crate) fn cities_with_buildings(&self) -> impl Iterator<Item = CityId> {
        self.state.buildings.keys().copied()
    }

    pub fn has(&self, id: &str) -> bool {
        self.state.acquired.contains_key(id)
    }

    pub(crate) fn require_unlock(&self, content: &Content, id: &str) -> Result<(), Refusal> {
        if let Some(tech) = content.unlocked_by.get(id)
            && !self.has(tech)
        {
            return Err(Refusal::Locked(tech.clone()));
        }
        Ok(())
    }

    pub fn lose(&mut self, id: &str, city: Option<CityId>) {
        if let Some(city) = city {
            if let Some(buildings) = self.state.buildings.get_mut(&city) {
                buildings.remove(id);
            }
            if let Some(closed) = self.state.closed.get_mut(&city) {
                closed.remove(id);
                self.state.closed.retain(|_, closed| !closed.is_empty());
            }
        } else {
            self.state.acquired.remove(id);
        }
    }

    pub fn workers_granted(&self) -> u32 {
        self.state.workers
    }

    pub(crate) fn buildings(&self, city: CityId) -> &BTreeSet<String> {
        static EMPTY: BTreeSet<String> = BTreeSet::new();
        self.state.buildings.get(&city).unwrap_or(&EMPTY)
    }

    pub(crate) fn closed(&self, city: CityId) -> &BTreeSet<String> {
        static NONE: BTreeSet<String> = BTreeSet::new();
        self.state.closed.get(&city).unwrap_or(&NONE)
    }

    pub(crate) fn close_only<'a>(&mut self, bills: impl Iterator<Item = &'a Bill>) {
        self.state.closed.clear();
        for bill in bills {
            let closed = self.state.closed.entry(bill.city).or_default();
            closed.insert(bill.building.clone());
        }
    }

    pub(crate) fn upkeep_in(&self, content: &Content, city: CityId) -> Quantity {
        let open = self
            .buildings(city)
            .iter()
            .filter(|id| self.is_open(city, id));
        Quantity::whole(open.map(|id| i64::from(content.upkeep(id))).sum())
    }

    pub(crate) fn bills(&self, content: &Content) -> Vec<Bill> {
        let standing = self.state.buildings.iter();
        let standing = standing.flat_map(|(&city, ids)| ids.iter().map(move |id| (city, id)));
        let bills = standing.map(|(city, id)| Bill {
            city,
            building: id.clone(),
            gold: Quantity::whole(content.upkeep(id).into()),
        });
        let mut bills: Vec<_> = bills.filter(|bill| bill.gold > Quantity::ZERO).collect();
        bills.sort_by(|one, other| {
            let rank = |bill: &Bill| (Reverse(bill.gold), Reverse(bill.city));
            (rank(one), &one.building).cmp(&(rank(other), &other.building))
        });
        bills
    }

    fn is_open(&self, city: CityId, building: &str) -> bool {
        self.buildings(city).contains(building) && !self.closed(city).contains(building)
    }

    fn active(&self, id: &str, source: &Source, situation: Situation) -> bool {
        let Situation { city, round, .. } = situation;
        match source {
            Source::Connection => situation.connected,
            Source::Celebration(_) => situation.celebrating,
            Source::Training { .. }
            | Source::Improvement { .. }
            | Source::Road { .. }
            | Source::Resource(_)
            | Source::NaturalWonder { .. }
            | Source::Ruins
            | Source::Process
            | Source::Upkeep(_)
            | Source::Happiness(_)
            | Source::Civilization(_)
            | Source::CityState(_) => false,
            Source::Building { .. } => self.is_open(city, id),
            Source::Technology(_) | Source::Policy => self
                .state
                .acquired
                .get(id)
                .is_some_and(|&start| round >= start),
            Source::GoldenAge(age) => self.settlements_left(id, age, round) > 0,
        }
    }

    fn settlements_left(&self, golden_age: &str, age: &Age, next: u32) -> u32 {
        let start = self.state.acquired.get(golden_age);
        start.map_or(0, |start| {
            start.saturating_add(age.length()).saturating_sub(next)
        })
    }

    pub(crate) fn golden_settlements_left(&self, content: &Content, next: u32) -> u32 {
        let golden_age = content.golden_age.as_ref();
        golden_age.map_or(0, |(id, age)| self.settlements_left(id, age, next))
    }

    pub fn outside_golden_ages(&self, content: &Content) -> Self {
        let mut usual = self.clone();
        if let Some((id, _)) = &content.golden_age {
            usual.lose(id, None);
        }
        usual
    }

    pub fn in_a_golden_age(&self, content: &Content, round: u32) -> Self {
        let mut golden = self.clone();
        if let Some((id, _)) = &content.golden_age {
            golden.state.acquired.insert(id.clone(), round);
        }
        golden
    }

    fn holds(&self, content: &Content, effect: &Effect, situation: Situation) -> bool {
        effect.conditions.iter().all(|condition| match condition {
            Condition::Building(id) => self.is_open(situation.city, id),
            Condition::GoldenAge => content.entries.iter().any(|(id, entry)| {
                matches!(entry.source, Source::GoldenAge(_))
                    && self.active(id, &entry.source, situation)
            }),
        })
    }

    pub(crate) fn stats<'a>(
        &'a self,
        content: &'a Content,
        situation: Situation,
    ) -> impl Iterator<Item = (&'a str, Stat, u32)> {
        let entries = content.with_stats.iter();
        let entries = entries.map(|id| (id.as_str(), &content.entries[id]));
        let active = entries.filter(move |(id, entry)| self.active(id, &entry.source, situation));
        active.flat_map(move |(id, entry)| {
            entry.effects.iter().filter_map(move |effect| {
                let Kind::Stat(stat) = &effect.kind else {
                    return None;
                };
                let (Amount::Flat(amount) | Amount::Percent(amount)) = effect.amount;
                let count = match effect.per {
                    Some(Count::Citizens(group)) => situation.population / u32::from(group.get()),
                    _ => 1,
                };
                let holds = self.holds(content, effect, situation);
                holds.then_some((id, *stat, u32::from(amount) * count))
            })
        })
    }

    pub(crate) fn growth(&self, content: &Content, situation: Situation) -> u32 {
        let stats = self.stats(content, situation);
        let faster = stats.filter(|(_, stat, _)| *stat == Stat::Growth);
        faster.map(|(.., percent)| percent).sum()
    }

    pub fn ledger(
        &self,
        content: &Content,
        situation: Situation,
        tiles: impl IntoIterator<Item = (Yields, Option<Improvement>)>,
    ) -> Ledger {
        let mut food = 0;
        let mut production = 0;
        let mut gold = 0;
        let mut science = 0;
        let mut culture = 0;
        let mut improved = BTreeMap::new();
        for (yields, improvement) in tiles {
            food += i64::from(yields.food);
            production += i64::from(yields.production);
            gold += i64::from(yields.gold);
            science += i64::from(yields.science);
            culture += i64::from(yields.culture);
            if let Some(improvement) = improvement {
                *improved.entry(improvement).or_default() += 1;
            }
        }
        let mut lines = Vec::new();
        for (kind, value) in [
            (Yield::Food, food),
            (Yield::Production, production),
            (Yield::Gold, gold),
            (Yield::Science, science),
            (Yield::Culture, culture),
        ] {
            if value != 0 {
                lines.push(LedgerLine {
                    source: "worked_tiles".to_owned(),
                    of: kind,
                    amount: Amount::Flat(value),
                    from: None,
                    upkeep: false,
                });
            }
        }
        for (id, entry) in &content.entries {
            if !self.active(id, &entry.source, situation) {
                continue;
            }
            for effect in &entry.effects {
                let Kind::Yield(kind) = effect.kind else {
                    continue;
                };
                let count = match effect.per {
                    None => 1,
                    Some(Count::WorkedImprovement(counted)) => {
                        improved.get(&counted).copied().unwrap_or_default()
                    }
                    Some(Count::Citizens(group)) => {
                        i64::from(situation.population / u32::from(group.get()))
                    }
                };
                if count == 0 || !self.holds(content, effect, situation) {
                    continue;
                }
                let amount = match effect.amount {
                    Amount::Flat(n) => Amount::Flat(i64::from(n) * count),
                    Amount::Percent(n) => Amount::Percent(i64::from(n) * count),
                };
                lines.push(LedgerLine {
                    source: id.clone(),
                    of: kind,
                    amount,
                    from: None,
                    upkeep: false,
                });
            }
        }
        for id in self.buildings(situation.city) {
            let upkeep = content.upkeep(id);
            if upkeep > 0 && self.is_open(situation.city, id) {
                lines.push(LedgerLine {
                    source: id.clone(),
                    of: Yield::Gold,
                    amount: Amount::Flat(-i64::from(upkeep)),
                    from: None,
                    upkeep: true,
                });
            }
        }
        Ledger::from_lines(lines)
    }
}

impl Ledger {
    fn from_lines(lines: Vec<LedgerLine>) -> Self {
        let mut flat = [0; 5];
        let mut percent = [100; 5];
        let mut owed = [0; 5];
        for line in &lines {
            let index = line.of as usize;
            match line.amount {
                Amount::Flat(value) if line.upkeep => owed[index] += value,
                Amount::Flat(value) => flat[index] += value,
                Amount::Percent(value) => percent[index] += value,
            }
        }
        let yield_of = |kind: Yield| {
            let i = kind as usize;
            Quantity(i128::from(flat[i]) * i128::from(percent[i])) + Quantity::whole(owed[i])
        };
        let total = Output {
            food: yield_of(Yield::Food),
            production: yield_of(Yield::Production),
            gold: yield_of(Yield::Gold),
            science: yield_of(Yield::Science),
            culture: yield_of(Yield::Culture),
        };
        Self { total, lines }
    }

    pub(crate) fn lowered(mut self, source: &str, percent: u32) -> Self {
        self.lines.retain(|line| line.from.is_none());
        for of in [
            Yield::Production,
            Yield::Gold,
            Yield::Science,
            Yield::Culture,
        ] {
            let mut lines = self.lines.iter();
            let is_made = lines.any(|line| {
                line.of == of && !line.upkeep && matches!(line.amount, Amount::Flat(1..))
            });
            if is_made {
                self.lines.push(LedgerLine {
                    source: source.to_owned(),
                    of,
                    amount: Amount::Percent(-i64::from(percent)),
                    from: None,
                    upkeep: false,
                });
            }
        }
        Self::from_lines(self.lines)
    }

    pub(crate) fn converting(mut self, process: &str, effects: &[Effect]) -> Self {
        let production = self.total.production;
        for effect in effects {
            let (Kind::Yield(kind), Amount::Percent(share)) = (&effect.kind, effect.amount) else {
                unreachable!("validated process")
            };
            let share = i64::from(share);
            let received = self.total.of_mut(*kind);
            *received = *received + Quantity(production.0 * i128::from(share) / 100);
            self.lines.push(LedgerLine {
                source: process.to_owned(),
                of: *kind,
                amount: Amount::Percent(share),
                from: Some(Yield::Production),
                upkeep: false,
            });
        }
        self
    }
}

impl Output {
    fn of_mut(&mut self, kind: Yield) -> &mut Quantity {
        match kind {
            Yield::Food => &mut self.food,
            Yield::Production => &mut self.production,
            Yield::Gold => &mut self.gold,
            Yield::Science => &mut self.science,
            Yield::Culture => &mut self.culture,
        }
    }
}
