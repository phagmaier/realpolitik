use serde::{Deserialize, Deserializer, Serialize};

use crate::content::{Amount, Effect, Granted, Kind, Source, Yield};
use crate::interned::interned;
use crate::{
    Climate, Content, Feature, Resource, ResourceKind, Rulebook, Terrain, TileDefinition, Yields,
};

pub const FEWEST_DEPOSITS: u16 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct NaturalWonder(&'static str);

impl NaturalWonder {
    pub fn named(id: &str) -> Self {
        Self(interned(id))
    }

    pub fn id(self) -> &'static str {
        self.0
    }
}

impl<'de> Deserialize<'de> for NaturalWonder {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(|id| Self::named(&id))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Habitat<'a> {
    pub terrain: Terrain,
    pub climates: &'a [Climate],
    pub feature: Option<Feature>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Occurrence<'a> {
    pub resource: Resource,
    pub kind: ResourceKind,
    pub habitat: Habitat<'a>,
    pub deposits: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Landmark<'a> {
    pub wonder: NaturalWonder,
    pub habitat: Habitat<'a>,
    pub yields: Yields,
}

impl Habitat<'_> {
    pub fn suits(&self, tile: &TileDefinition) -> bool {
        self.terrain == tile.terrain
            && self.climates.contains(&tile.climate)
            && self
                .feature
                .is_none_or(|needed| tile.feature == Some(needed))
    }
}

impl Content {
    pub fn occurrences(&self) -> impl Iterator<Item = Occurrence<'_>> {
        self.resources.iter().filter_map(|(&resource, deposit)| {
            let found = deposit.found.as_ref()?;
            let connected_by = self.entries.get(deposit.improvement.id());
            let Some(Source::Improvement { terrain, .. }) = connected_by.map(|it| &it.source)
            else {
                unreachable!("validated resource")
            };
            Some(Occurrence {
                resource,
                kind: deposit.kind,
                habitat: Habitat {
                    terrain: *terrain,
                    climates: &found.climates,
                    feature: found.feature,
                },
                deposits: found.deposits.into(),
            })
        })
    }

    pub fn landmarks(&self) -> impl Iterator<Item = Landmark<'_>> {
        self.entries.iter().filter_map(|(id, entry)| {
            let Source::NaturalWonder { terrain, climates } = &entry.source else {
                return None;
            };
            Some(Landmark {
                wonder: NaturalWonder::named(id),
                habitat: Habitat {
                    terrain: *terrain,
                    climates,
                    feature: None,
                },
                yields: Yields::default()
                    .with(&entry.effects)
                    .expect("validated natural wonder"),
            })
        })
    }

    pub fn has_ruins(&self) -> bool {
        self.contents_of_ruins().next().is_some()
    }

    pub(crate) fn contents_of_ruins(&self) -> impl Iterator<Item = (&str, &Effect)> {
        self.entries
            .iter()
            .filter(|(_, entry)| matches!(entry.source, Source::Ruins))
            .map(|(id, entry)| (id.as_str(), &entry.effects[0]))
    }

    pub(crate) fn check_ruins(&self) -> Result<(), String> {
        for (id, entry) in &self.entries {
            if !matches!(entry.source, Source::Ruins) {
                continue;
            }
            let [effect] = &entry.effects[..] else {
                return Err(format!("entries.{id}.effects: ruins hold one thing"));
            };
            let can_be_found = matches!(
                effect.kind,
                Kind::Pay(Yield::Gold | Yield::Science | Yield::Culture)
                    | Kind::Grant(Granted::Citizen)
                    | Kind::Chart
            );
            let is_simple = effect.per.is_none() && effect.conditions.is_empty();
            if !can_be_found || !is_simple || !matches!(effect.amount, Amount::Flat(1..)) {
                return Err(format!(
                    "entries.{id}.effects[0]: ruins hold an unconditional flat amount of gold, \
                     science, culture, citizens or charted land"
                ));
            }
        }
        let useful_to_anyone =
            |(_, effect): (&str, &Effect)| matches!(effect.kind, Kind::Pay(Yield::Gold));
        if self.has_ruins() && !self.contents_of_ruins().any(useful_to_anyone) {
            return Err("entries: some ruins must hold gold, which anyone can use".into());
        }
        Ok(())
    }
}

impl Rulebook {
    pub(crate) fn check_wonder(&self, tile: &TileDefinition) -> Result<(), String> {
        let Some(wonder) = tile.wonder else {
            return Ok(());
        };
        let entry = self.content.entries.get(wonder.id());
        match entry.map(|entry| &entry.source) {
            Some(Source::NaturalWonder { terrain, .. }) if *terrain == tile.terrain => Ok(()),
            Some(Source::NaturalWonder { .. }) => {
                Err(format!("{:?} needs other ground", wonder.id()))
            }
            _ => Err(format!("there is no natural wonder {:?}", wonder.id())),
        }
    }

    pub(crate) fn check_ruins(&self, tile: &TileDefinition) -> Result<(), String> {
        let is_bare = tile.resource.is_none() && tile.improvement.is_none() && tile.road.is_none();
        if !tile.ruins {
            Ok(())
        } else if tile.terrain.land_cost().is_none() {
            Err("no unit can enter it".into())
        } else if !is_bare {
            Err("ruins need a hex without a deposit, improvement or road".into())
        } else if !self.content.has_ruins() {
            Err("these rules have nothing to find in ruins".into())
        } else {
            Ok(())
        }
    }
}
