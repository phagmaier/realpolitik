use std::collections::BTreeMap;
use std::fmt;
use std::num::NonZeroU16;

use serde::de::{Error, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Clone, Debug)]
pub struct Content {
    pub(crate) entries: BTreeMap<String, Entry>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Entry {
    pub source: Source,
    pub effects: Vec<Effect>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Source {
    Building,
    Technology,
    Policy,
    GoldenAge { rounds: NonZeroU16 },
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Effect {
    pub kind: Kind,
    pub amount: Amount<u16>,
    pub per: Option<Count>,
    #[serde(default)]
    pub conditions: Vec<Condition>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Kind {
    Yield(Resource),
    Grant(Unit),
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Resource {
    Food,
    Production,
    Gold,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Unit {
    Worker,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Amount<T> {
    Flat(T),
    Percent(T),
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Count {
    WorkedMine,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Condition {
    Building(String),
    GoldenAge,
}

impl Entry {
    pub(crate) fn worker_grant(&self) -> u32 {
        self.effects
            .iter()
            .filter_map(|effect| match (effect.kind, effect.amount) {
                (Kind::Grant(Unit::Worker), Amount::Flat(n)) => Some(u32::from(n)),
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
        let content = Self {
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
                if matches!(effect.kind, Kind::Grant(_))
                    && (!matches!(effect.amount, Amount::Flat(1..))
                        || effect.per.is_some()
                        || !effect.conditions.is_empty())
                {
                    return Err(format!(
                        "{}: grants need an unconditional positive flat amount",
                        path()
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
        Ok(content)
    }

    pub(crate) fn is_building(&self, id: &str) -> bool {
        self.entries
            .get(id)
            .is_some_and(|entry| entry.source == Source::Building)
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
