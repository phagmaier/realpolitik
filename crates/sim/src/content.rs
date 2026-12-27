use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::num::{NonZeroU16, NonZeroU32};

use serde::de::{Error, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};

use crate::naming::SECOND_CHOICE;
use crate::resource::Deposit;
use crate::{
    Cause, Climate, FEWEST_DEPOSITS, Improvement, Resource, ResourceKind, Terrain, UnitKind,
};

#[derive(Clone, Debug)]
pub struct Content {
    pub(crate) entries: BTreeMap<String, Entry>,
    pub(crate) unlocked_by: BTreeMap<String, String>,
    pub(crate) improvements: BTreeSet<Improvement>,
    pub(crate) resources: BTreeMap<Resource, Deposit>,
    pub(crate) rates: Option<Rates>,
    pub(crate) expectations: Option<Expectations>,
    pub(crate) with_stats: Vec<String>,
    pub(crate) unhappiness: Option<String>,
    pub(crate) golden_age: Option<(String, Age)>,
    pub(crate) celebration: Option<Wishes>,
    needs: Vec<(UnitKind, Resource)>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Entry {
    pub source: Source,
    pub effects: Vec<Effect>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Source {
    Building {
        cost: NonZeroU32,
        #[serde(default)]
        upkeep: u16,
        #[serde(default)]
        requires_unlock: bool,
    },
    Training {
        unit: UnitKind,
        cost: NonZeroU32,
        needs: Option<Resource>,
    },
    Improvement {
        terrain: Terrain,
        rounds: NonZeroU16,
        #[serde(default)]
        only_on_deposit: bool,
    },
    Road {
        rounds: NonZeroU16,
    },
    Resource(Deposit),
    NaturalWonder {
        terrain: Terrain,
        climates: Vec<Climate>,
    },
    Ruins,
    Technology(Technology),
    Policy,
    Process,
    Connection,
    Upkeep(Rates),
    Happiness(Expectations),
    GoldenAge(Age),
    Celebration(Wishes),
    Civilization(Civilization),
    CityState(CityState),
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Rates {
    pub free_units: u16,
    pub gold_per_unit: u16,
    pub road_hexes_per_gold: NonZeroU16,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Expectations {
    pub rounds_between_censuses: NonZeroU16,
    pub smallest_city: NonZeroU16,
    pub percent_of_median: u16,
    pub percent_per_city: u16,
    pub happy_in_capital: u16,
    pub happy_per_luxury: u16,
    pub slowdown_per_point: u16,
    pub most_slowdown: u16,
    pub yield_loss: u16,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Age {
    pub rounds: NonZeroU16,
    pub cost: Option<AgeCost>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AgeCost {
    pub first: NonZeroU16,
    pub more_each_time: u16,
    pub percent_per_city: u16,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Wishes {
    pub rounds: NonZeroU16,
    pub smallest_city: NonZeroU16,
    pub patience: NonZeroU16,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Civilization {
    pub name: String,
    pub cities: Vec<String>,
    pub sources: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CityState {
    pub name: String,
    pub sources: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Technology {
    pub era: Era,
    pub cost: NonZeroU32,
    pub prerequisites: Vec<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Era {
    Ancient,
}

fn check_city_name<'a>(name: &'a str, taken: &mut BTreeSet<&'a str>) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err("missing".into());
    }
    if name.starts_with(SECOND_CHOICE) {
        return Err(format!("{name:?} is kept for a list that runs out"));
    }
    if name.contains(|letter: char| letter.is_ascii_digit()) {
        return Err(format!("{name:?} contains a number"));
    }
    if !taken.insert(name) {
        return Err(format!("{name:?} is listed twice"));
    }
    Ok(())
}

impl Source {
    fn needs_unlock(&self) -> bool {
        matches!(
            self,
            Self::Improvement { .. }
                | Self::Road { .. }
                | Self::Building {
                    requires_unlock: true,
                    ..
                }
        )
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Effect {
    pub kind: Kind,
    pub amount: Amount<u16>,
    pub per: Option<Count>,
    #[serde(default)]
    pub conditions: Vec<Condition>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Yield(Yield),
    Grant(Granted),
    Unlock(String),
    Pay(Yield),
    Chart,
    Stat(Stat),
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Stat {
    Happiness,
    Ease(Cause),
    Growth,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Yield {
    Food,
    Production,
    Gold,
    Science,
    Culture,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Granted {
    Worker,
    Citizen,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Amount<T> {
    Flat(T),
    Percent(T),
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Count {
    WorkedImprovement(Improvement),
    Citizens(NonZeroU16),
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Condition {
    Building(String),
    GoldenAge,
}

impl Age {
    pub(crate) fn length(&self) -> u32 {
        self.rounds.get().into()
    }
}

impl Entry {
    pub(crate) fn worker_grant(&self) -> u32 {
        self.effects
            .iter()
            .filter_map(|effect| match (&effect.kind, effect.amount) {
                (Kind::Grant(Granted::Worker), Amount::Flat(n)) => Some(u32::from(n)),
                _ => None,
            })
            .sum()
    }
}

impl Content {
    pub fn load(text: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct File {
            version: u16,
            #[serde(deserialize_with = "unique_entries")]
            entries: BTreeMap<String, Entry>,
        }

        let mut json = serde_json::Deserializer::from_str(text);
        let file: File = serde_path_to_error::deserialize(&mut json).map_err(|e| e.to_string())?;
        json.end().map_err(|e| e.to_string())?;
        if file.version != 1 {
            return Err(format!(
                "version: unsupported content version {}",
                file.version
            ));
        }
        let improvements = file
            .entries
            .iter()
            .filter(|(_, entry)| {
                matches!(
                    entry.source,
                    Source::Improvement { .. } | Source::Road { .. }
                )
            })
            .map(|(id, _)| Improvement::named(id))
            .collect();
        let sources = || file.entries.iter().map(|(id, entry)| (id, &entry.source));
        let resources = sources()
            .filter_map(|(id, source)| match source {
                Source::Resource(deposit) => Some((Resource::named(id), deposit.clone())),
                _ => None,
            })
            .collect();
        let needs = sources()
            .filter_map(|(_, source)| match source {
                Source::Training { unit, needs, .. } => Some((*unit, (*needs)?)),
                _ => None,
            })
            .collect();
        let rates = sources().find_map(|(_, source)| match source {
            Source::Upkeep(rates) => Some(*rates),
            _ => None,
        });
        let happiness = sources().find_map(|(id, source)| match source {
            Source::Happiness(expectations) => Some((id.clone(), *expectations)),
            _ => None,
        });
        let golden_age = sources().find_map(|(id, source)| match source {
            Source::GoldenAge(age) => Some((id.clone(), *age)),
            _ => None,
        });
        let celebration = sources().find_map(|(_, source)| match source {
            Source::Celebration(wishes) => Some(*wishes),
            _ => None,
        });
        let has_stats = |entry: &Entry| {
            let mut effects = entry.effects.iter();
            effects.any(|effect| matches!(effect.kind, Kind::Stat(_)))
        };
        let with_stats = file.entries.iter().filter(|(_, entry)| has_stats(entry));
        let with_stats = with_stats.map(|(id, _)| id.clone()).collect();
        let mut content = Self {
            unlocked_by: BTreeMap::new(),
            improvements,
            resources,
            rates,
            expectations: happiness.as_ref().map(|(_, expectations)| *expectations),
            unhappiness: happiness.map(|(id, _)| id),
            golden_age,
            celebration,
            with_stats,
            needs,
            entries: file.entries,
        };
        let mut effect_count = 0;
        for (id, entry) in &content.entries {
            if id.is_empty() || id == "worked_tiles" {
                return Err(format!("entries: invalid source ID {id:?}"));
            }
            effect_count += entry.effects.len();
            if effect_count > usize::from(u16::MAX) {
                return Err(format!(
                    "entries.{id}.effects: content exceeds 65535 effects"
                ));
            }
            for (index, effect) in entry.effects.iter().enumerate() {
                let path = || format!("entries.{id}.effects[{index}]");
                let unconditional = effect.per.is_none() && effect.conditions.is_empty();
                if let Kind::Unlock(target) = &effect.kind {
                    if !matches!(entry.source, Source::Technology(_))
                        || !unconditional
                        || effect.amount != Amount::Flat(1)
                        || !content
                            .entries
                            .get(target)
                            .is_some_and(|e| e.source.needs_unlock())
                    {
                        return Err(format!("{}.kind.unlock: invalid unlock {target:?}", path()));
                    }
                    if let Some(previous) = content.unlocked_by.insert(target.clone(), id.clone()) {
                        return Err(format!(
                            "{}.kind.unlock: {target:?} already unlocked by {previous:?}",
                            path()
                        ));
                    }
                }
                if matches!(
                    entry.source,
                    Source::Improvement { .. } | Source::Resource(_) | Source::NaturalWonder { .. }
                ) && (!matches!(effect.kind, Kind::Yield(_))
                    || !unconditional
                    || !matches!(effect.amount, Amount::Flat(1..)))
                {
                    return Err(format!(
                        "{}: improvements and resources need unconditional flat yields, as \
                         natural wonders do",
                        path()
                    ));
                }
                if matches!(
                    effect.kind,
                    Kind::Pay(_) | Kind::Chart | Kind::Grant(Granted::Citizen)
                ) && !matches!(entry.source, Source::Ruins)
                {
                    return Err(format!("{}.kind: only ruins hold this", path()));
                }
                if matches!(entry.source, Source::Process)
                    && (matches!(
                        effect.kind,
                        Kind::Yield(Yield::Production) | Kind::Grant(_) | Kind::Unlock(_)
                    ) || !unconditional
                        || !matches!(effect.amount, Amount::Percent(1..=100)))
                {
                    return Err(format!(
                        "{}: a process turns 1 to 100 percent of production into another yield",
                        path()
                    ));
                }
                if matches!(effect.kind, Kind::Stat(_)) {
                    content
                        .check_stat(entry, effect)
                        .map_err(|problem| format!("{}: {problem}", path()))?;
                }
                if matches!(entry.source, Source::Connection)
                    && !matches!(effect.kind, Kind::Yield(_))
                {
                    return Err(format!("{}: a connection only changes yields", path()));
                }
                if matches!(entry.source, Source::Celebration(_))
                    && (!matches!(effect.kind, Kind::Stat(Stat::Growth))
                        || !effect.conditions.is_empty())
                {
                    return Err(format!(
                        "{}: a celebration only speeds growth, without conditions",
                        path()
                    ));
                }
                if matches!(effect.kind, Kind::Grant(_))
                    && (!matches!(effect.amount, Amount::Flat(1..)) || !unconditional)
                {
                    return Err(format!(
                        "{}: grants need an unconditional positive flat amount",
                        path()
                    ));
                }
                if let Some(Count::WorkedImprovement(counted)) = &effect.per
                    && !content.changes_yields(*counted)
                {
                    return Err(format!(
                        "{}.per.worked_improvement: no improvement {:?}",
                        path(),
                        counted.id()
                    ));
                }
                for (i, condition) in effect.conditions.iter().enumerate() {
                    if let Condition::Building(building) = condition
                        && !content.is_building(building)
                    {
                        return Err(format!(
                            "{}.conditions[{i}].building: no building {building:?}",
                            path()
                        ));
                    }
                }
            }
        }
        content.validate_graph()?;
        content.check_ruins()?;
        content.validate_names()?;
        Ok(content)
    }

    fn check_stat(&self, entry: &Entry, effect: &Effect) -> Result<(), &'static str> {
        let holds_a_stat = matches!(
            entry.source,
            Source::Building { .. }
                | Source::Technology(_)
                | Source::Policy
                | Source::GoldenAge(_)
                | Source::Celebration(_)
        );
        let speeds_growth = matches!(effect.kind, Kind::Stat(Stat::Growth));
        if !holds_a_stat {
            Err("only buildings, technologies, policies, golden ages and celebrations change this")
        } else if speeds_growth && !matches!(effect.amount, Amount::Percent(1..)) {
            Err("growth changes by a percentage")
        } else if speeds_growth && effect.per.is_some() {
            Err("a change in growth does not depend on a count")
        } else if speeds_growth {
            Ok(())
        } else if self.expectations.is_none() {
            Err("these rules have no happiness to change")
        } else if !matches!(effect.amount, Amount::Flat(1..)) {
            Err("happiness counts whole citizens")
        } else if matches!(effect.per, Some(Count::WorkedImprovement(_))) {
            Err("happiness cannot depend on worked improvements")
        } else {
            Ok(())
        }
    }

    pub(crate) fn trains(&self, kind: UnitKind) -> bool {
        self.entries
            .values()
            .any(|entry| matches!(&entry.source, Source::Training { unit, .. } if *unit == kind))
    }

    pub(crate) fn needed_by(&self, unit: UnitKind) -> Option<Resource> {
        let mut needs = self.needs.iter();
        needs
            .find(|(kind, _)| *kind == unit)
            .map(|&(_, resource)| resource)
    }

    pub(crate) fn upkeep(&self, building: &str) -> u16 {
        match self.entries.get(building).map(|entry| &entry.source) {
            Some(Source::Building { upkeep, .. }) => *upkeep,
            _ => 0,
        }
    }

    pub(crate) fn is_building(&self, id: &str) -> bool {
        self.entries
            .get(id)
            .is_some_and(|entry| matches!(entry.source, Source::Building { .. }))
    }

    pub(crate) fn technology(&self, id: &str) -> Option<&Technology> {
        match &self.entries.get(id)?.source {
            Source::Technology(tech) => Some(tech),
            _ => None,
        }
    }

    pub(crate) fn civilization(&self, id: &str) -> Option<&Civilization> {
        match &self.entries.get(id)?.source {
            Source::Civilization(civilization) => Some(civilization),
            _ => None,
        }
    }

    pub(crate) fn civilizations(&self) -> impl Iterator<Item = (&str, &Civilization)> + Clone {
        self.entries
            .iter()
            .filter_map(|(id, entry)| match &entry.source {
                Source::Civilization(civilization) => Some((id.as_str(), civilization)),
                _ => None,
            })
    }

    pub(crate) fn city_state(&self, id: &str) -> Option<&CityState> {
        match &self.entries.get(id)?.source {
            Source::CityState(city_state) => Some(city_state),
            _ => None,
        }
    }

    pub(crate) fn city_states(&self) -> impl Iterator<Item = (&str, &CityState)> {
        let ids = self.entries.keys();
        ids.filter_map(|id| Some((id.as_str(), self.city_state(id)?)))
    }

    pub fn civilization_ids(&self) -> impl Iterator<Item = &str> {
        self.civilizations().map(|(id, _)| id)
    }

    pub fn city_state_ids(&self) -> impl Iterator<Item = &str> {
        self.city_states().map(|(id, _)| id)
    }

    fn validate_names(&self) -> Result<(), String> {
        if self.civilizations().next().is_none() {
            return Err("entries: no civilization".into());
        }
        let mut names = BTreeSet::new();
        for (id, civilization) in self.civilizations() {
            let at = |field: &str, problem: &str| {
                Err(format!(
                    "entries.{id}.source.civilization.{field}: {problem}"
                ))
            };
            if !self.entries[id].effects.is_empty() {
                return Err(format!(
                    "entries.{id}.effects: a civilization has no effects yet"
                ));
            }
            if civilization.name.trim().is_empty() {
                return at("name", "missing");
            }
            if civilization.cities.is_empty() {
                return at("cities", "a civilization needs a city name");
            }
            if civilization.sources.is_empty() {
                return at("sources", "city names need a source");
            }
            for (index, city) in civilization.cities.iter().enumerate() {
                let field = format!("cities[{index}]");
                if let Err(problem) = check_city_name(city, &mut names) {
                    return at(&field, &problem);
                }
            }
        }
        for (id, city_state) in self.city_states() {
            let at = |field: &str, problem: &str| {
                Err(format!("entries.{id}.source.city_state.{field}: {problem}"))
            };
            if !self.entries[id].effects.is_empty() {
                return Err(format!(
                    "entries.{id}.effects: a city-state has no effects yet"
                ));
            }
            if city_state.sources.is_empty() {
                return at("sources", "a city name needs a source");
            }
            if let Err(problem) = check_city_name(&city_state.name, &mut names) {
                return at("name", &problem);
            }
        }
        Ok(())
    }

    pub(crate) fn is_road(&self, improvement: Improvement) -> bool {
        self.entries
            .get(improvement.id())
            .is_some_and(|entry| matches!(entry.source, Source::Road { .. }))
    }

    pub(crate) fn changes_yields(&self, improvement: Improvement) -> bool {
        self.improvements.contains(&improvement) && !self.is_road(improvement)
    }

    fn validate_graph(&self) -> Result<(), String> {
        let mut trained = BTreeSet::new();
        let mut road = None;
        let mut rates = None;
        let mut happiness = None;
        let mut golden_age = None;
        let mut celebration = None;
        for (id, entry) in &self.entries {
            match &entry.source {
                Source::GoldenAge(age) => {
                    if let Some(earlier) = golden_age.replace(id) {
                        return Err(format!(
                            "entries.{id}.source.golden_age: {earlier:?} is the golden age already"
                        ));
                    }
                    if age.cost.is_some() && self.expectations.is_none() {
                        return Err(format!(
                            "entries.{id}.source.golden_age.cost: these rules have no happiness \
                             to pay it"
                        ));
                    }
                }
                Source::Celebration(_) => {
                    if let Some(earlier) = celebration.replace(id) {
                        return Err(format!(
                            "entries.{id}.source.celebration: {earlier:?} is the celebration already"
                        ));
                    }
                    if entry.effects.is_empty() {
                        return Err(format!("entries.{id}.effects: a celebration needs one"));
                    }
                }
                Source::Happiness(expectations) => {
                    if !entry.effects.is_empty() {
                        return Err(format!("entries.{id}.effects: happiness has no effects"));
                    }
                    if let Some(earlier) = happiness.replace(id) {
                        return Err(format!(
                            "entries.{id}.source.happiness: {earlier:?} sets the rules already"
                        ));
                    }
                    for (field, percent) in [
                        ("most_slowdown", expectations.most_slowdown),
                        ("yield_loss", expectations.yield_loss),
                    ] {
                        if percent >= 100 {
                            return Err(format!(
                                "entries.{id}.source.happiness.{field}: it must leave something"
                            ));
                        }
                    }
                }
                Source::Upkeep(_) => {
                    if !entry.effects.is_empty() {
                        return Err(format!("entries.{id}.effects: upkeep has no effects"));
                    }
                    if let Some(earlier) = rates.replace(id) {
                        return Err(format!(
                            "entries.{id}.source.upkeep: {earlier:?} sets the rates already"
                        ));
                    }
                }
                Source::Building { upkeep: 1.., .. }
                    if entry
                        .effects
                        .iter()
                        .any(|effect| matches!(effect.kind, Kind::Yield(Yield::Gold))) =>
                {
                    return Err(format!(
                        "entries.{id}.source.building.upkeep: a building that yields gold has none"
                    ));
                }
                Source::Road { .. } => {
                    if !entry.effects.is_empty() {
                        return Err(format!("entries.{id}.effects: a road has no effects"));
                    }
                    if let Some(earlier) = road.replace(id) {
                        return Err(format!(
                            "entries.{id}.source.road: {earlier:?} is a road already"
                        ));
                    }
                }
                Source::Technology(tech) => {
                    for (index, parent) in tech.prerequisites.iter().enumerate() {
                        if self.technology(parent).is_none() {
                            return Err(format!(
                                "entries.{id}.source.technology.prerequisites[{index}]: no technology {parent:?}"
                            ));
                        }
                    }
                    if !entry
                        .effects
                        .iter()
                        .any(|e| matches!(e.kind, Kind::Unlock(_)))
                    {
                        return Err(format!("entries.{id}.effects: technology has no unlock"));
                    }
                }
                Source::Improvement { terrain, .. } if terrain.land_cost().is_none() => {
                    return Err(format!(
                        "entries.{id}.source.improvement.terrain: a worker cannot enter it"
                    ));
                }
                Source::Improvement { .. } if entry.effects.is_empty() => {
                    return Err(format!(
                        "entries.{id}.effects: an improvement needs a yield"
                    ));
                }
                Source::Building {
                    requires_unlock: true,
                    ..
                } if !entry.effects.iter().any(|effect| {
                    matches!(effect.amount, Amount::Flat(1..) | Amount::Percent(1..))
                }) =>
                {
                    return Err(format!(
                        "entries.{id}.effects: an unlocked building needs a usable effect"
                    ));
                }
                Source::Process if entry.effects.is_empty() => {
                    return Err(format!("entries.{id}.effects: a process needs a yield"));
                }
                Source::NaturalWonder { terrain, .. } if terrain.land_cost().is_some() => {
                    return Err(format!(
                        "entries.{id}.source.natural_wonder.terrain: a unit could enter it"
                    ));
                }
                Source::NaturalWonder { climates, .. } if climates.is_empty() => {
                    return Err(format!(
                        "entries.{id}.source.natural_wonder.climates: it needs a climate"
                    ));
                }
                Source::NaturalWonder { .. } if entry.effects.is_empty() => {
                    return Err(format!(
                        "entries.{id}.effects: a natural wonder needs a yield"
                    ));
                }
                Source::Resource(deposit) => {
                    let connected_by = self.entries.get(deposit.improvement.id());
                    let Some(Source::Improvement { terrain, .. }) =
                        connected_by.map(|entry| &entry.source)
                    else {
                        return Err(format!(
                            "entries.{id}.source.resource.improvement: no improvement {:?}",
                            deposit.improvement.id()
                        ));
                    };
                    if let Some(found) = &deposit.found {
                        let at = |field: &str, problem: &str| {
                            Err(format!(
                                "entries.{id}.source.resource.found.{field}: {problem}"
                            ))
                        };
                        if found.climates.is_empty() {
                            return at("climates", "it needs a climate");
                        }
                        if found.deposits < FEWEST_DEPOSITS {
                            return at("deposits", "a world holds at least two");
                        }
                        if found.feature.is_some() && *terrain != Terrain::Plain {
                            return at("feature", "only a plain can have one");
                        }
                    }
                    if deposit.kind == ResourceKind::Bonus && entry.effects.is_empty() {
                        return Err(format!(
                            "entries.{id}.effects: a bonus resource needs a yield"
                        ));
                    }
                }
                Source::Training { .. } if !entry.effects.is_empty() => {
                    return Err(format!("entries.{id}.effects: training has no effects"));
                }
                Source::Training { unit, needs, .. } => {
                    if !trained.insert(*unit) {
                        return Err(format!(
                            "entries.{id}.source.training.unit: another entry trains it"
                        ));
                    }
                    if needs.is_some() && *unit == UnitKind::Worker {
                        return Err(format!(
                            "entries.{id}.source.training.needs: a unit that effects grant cannot need a resource"
                        ));
                    }
                    if let Some(resource) = needs
                        && !self
                            .resources
                            .get(resource)
                            .is_some_and(|deposit| deposit.kind == ResourceKind::Strategic)
                    {
                        return Err(format!(
                            "entries.{id}.source.training.needs: no strategic resource {:?}",
                            resource.id()
                        ));
                    }
                }
                _ => {}
            }
        }
        for (id, entry) in &self.entries {
            if entry.source.needs_unlock() && !self.unlocked_by.contains_key(id) {
                return Err(format!("entries.{id}: missing technology unlock"));
            }
        }
        self.research_order(
            self.entries
                .keys()
                .filter(|id| self.technology(id).is_some()),
            |_| false,
        )?;
        Ok(())
    }
}

fn unique_entries<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<String, Entry>, D::Error> {
    struct Entries;

    impl<'de> Visitor<'de> for Entries {
        type Value = BTreeMap<String, Entry>;

        fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
            formatter.write_str("entries keyed by source ID")
        }

        fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
            let mut entries = BTreeMap::new();
            while let Some(id) = map.next_key::<String>()? {
                if entries.contains_key(&id) {
                    return Err(M::Error::custom(format!("{id:?} is listed twice")));
                }
                entries.insert(id, map.next_value()?);
            }
            Ok(entries)
        }
    }
    deserializer.deserialize_map(Entries)
}
