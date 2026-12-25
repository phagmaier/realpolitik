use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::num::{NonZeroU16, NonZeroU32};

use serde::{Deserialize, Serialize};

use crate::content::{Amount, Kind, Resource, Source};
use crate::exploration::{ActorId, Exploration, UnitDefinition};
use crate::hex::{Hex, MapSize};
use crate::{Content, Effects, Quantity};

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldDefinition {
    pub map: MapDefinition,
    pub city_center: Yields,
    pub buildings: Vec<BuildingDefinition>,
    #[serde(default)]
    pub sources: Vec<String>,
    #[serde(default)]
    pub known_technologies: Vec<BTreeSet<String>>,
    pub settler: Settler,
    #[serde(default)]
    pub actor: ActorId,
    #[serde(default)]
    pub units: Vec<UnitDefinition>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapDefinition {
    pub columns: NonZeroU16,
    pub rows: NonZeroU16,
    pub tiles: Vec<TileDefinition>,
    #[serde(default)]
    pub rivers: Vec<[Hex; 2]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TileDefinition {
    pub at: Hex,
    #[serde(default)]
    pub terrain: Terrain,
    #[serde(default)]
    pub yields: Yields,
    pub improvement: Option<Improvement>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Terrain {
    #[default]
    Plain,
    Hill,
    Woodland,
    Mountain,
    Coast,
}

impl Terrain {
    pub(crate) fn land_cost(self) -> Option<u8> {
        match self {
            Self::Plain => Some(1),
            Self::Hill | Self::Woodland => Some(2),
            Self::Mountain | Self::Coast => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Improvement {
    Farm,
    Mine,
}

impl Improvement {
    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Farm => "farm",
            Self::Mine => "mine",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Yields {
    pub food: u32,
    pub production: u32,
    pub gold: u32,
    pub science: u32,
    pub culture: u32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuildingDefinition {
    pub id: String,
    pub cost: NonZeroU32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct UnitId(pub u32);

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settler {
    pub id: UnitId,
    pub at: Hex,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InvalidDefinition {
    pub field: String,
    pub problem: String,
}

impl fmt::Display for InvalidDefinition {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        write!(formatter, "{}: {}", self.field, self.problem)
    }
}

impl std::error::Error for InvalidDefinition {}

#[derive(Clone, Debug)]
pub(crate) struct Rules {
    pub(crate) size: MapSize,
    tiles: BTreeMap<Hex, TileDefinition>,
    pub(crate) rivers: BTreeSet<[Hex; 2]>,
    pub(crate) content: Content,
    pub(crate) known_technologies: Vec<BTreeSet<String>>,
    pub(crate) city_center: Yields,
    building_costs: BTreeMap<String, NonZeroU32>,
}

impl Rules {
    pub(crate) fn tile(&self, at: Hex) -> TileDefinition {
        self.tiles.get(&at).copied().unwrap_or(TileDefinition {
            at,
            terrain: Terrain::Plain,
            yields: Yields::default(),
            improvement: None,
        })
    }

    pub(crate) fn yields_at(&self, hex: Hex) -> (Yields, Option<Improvement>) {
        let tile = self.tile(hex);
        (tile.yields, tile.improvement)
    }

    pub(crate) fn production_cost(&self, id: &str) -> Option<Quantity> {
        let cost = match &self.content.entries.get(id)?.source {
            Source::Building { cost, .. } => self.building_costs.get(id).unwrap_or(cost),
            Source::Training { cost, .. } => cost,
            _ => return None,
        };
        Some(Quantity::whole(i64::from(cost.get())))
    }

    pub(crate) fn improved_tile(
        &self,
        mut tile: TileDefinition,
        improvement: Improvement,
    ) -> Option<TileDefinition> {
        for effect in &self.content.entries[improvement.id()].effects {
            let (Kind::Yield(resource), Amount::Flat(n)) = (&effect.kind, effect.amount) else {
                unreachable!("validated improvement")
            };
            let value = match resource {
                Resource::Food => &mut tile.yields.food,
                Resource::Production => &mut tile.yields.production,
                Resource::Gold => &mut tile.yields.gold,
                Resource::Science => &mut tile.yields.science,
                Resource::Culture => &mut tile.yields.culture,
            };
            *value = value.checked_add(u32::from(n))?;
        }
        tile.improvement = Some(improvement);
        Some(tile)
    }

    pub(crate) fn update_tile(&mut self, tile: TileDefinition) {
        self.tiles.insert(tile.at, tile);
    }
}

impl WorldDefinition {
    pub(crate) fn validate(
        self,
        content: Content,
    ) -> Result<(Rules, Exploration, Effects), InvalidDefinition> {
        let mut rules = Rules {
            content,
            known_technologies: self.known_technologies,
            size: MapSize {
                columns: self.map.columns,
                rows: self.map.rows,
            },
            tiles: BTreeMap::new(),
            rivers: BTreeSet::new(),
            city_center: self.city_center,
            building_costs: BTreeMap::new(),
        };

        for (index, tile) in self.map.tiles.into_iter().enumerate() {
            let field = || format!("map.tiles[{index}].at");
            require_on_map(&rules, tile.at, field)?;
            if rules.tiles.insert(tile.at, tile).is_some() {
                return Err(invalid(field(), format!("{} is listed twice", tile.at)));
            }
        }

        for (index, mut edge) in self.map.rivers.into_iter().enumerate() {
            let field = || format!("map.rivers[{index}]");
            for bank in edge {
                require_on_map(&rules, bank, field)?;
            }
            if edge[0].distance(edge[1]) != 1 {
                return Err(invalid(field(), "river banks must be neighbors".into()));
            }
            edge.sort();
            if !rules.rivers.insert(edge) {
                return Err(invalid(field(), "river is listed twice".into()));
            }
        }

        for (index, building) in self.buildings.into_iter().enumerate() {
            let field = || format!("buildings[{index}].id");
            if !rules.content.is_building(&building.id) {
                return Err(invalid(
                    field(),
                    format!("unknown building {:?}", building.id),
                ));
            }
            if rules.building_costs.contains_key(&building.id) {
                return Err(invalid(
                    field(),
                    format!("{:?} is listed twice", building.id),
                ));
            }
            rules.building_costs.insert(building.id, building.cost);
        }

        for (index, known) in rules.known_technologies.iter().enumerate() {
            for id in known {
                if rules.content.technology(id).is_none() {
                    return Err(invalid(
                        format!("known_technologies[{index}]"),
                        format!("unknown technology {id:?}"),
                    ));
                }
            }
        }

        let mut effects = Effects::default();
        for (index, id) in self.sources.iter().enumerate() {
            effects
                .acquire(&rules.content, id, None, 1)
                .map_err(|problem| invalid(format!("sources[{index}]"), problem))?;
        }
        let exploration = Exploration::new(&rules, self.actor, self.settler, self.units)?;
        Ok((rules, exploration, effects))
    }
}

pub(crate) fn require_on_map(
    rules: &Rules,
    hex: Hex,
    field: impl Fn() -> String,
) -> Result<(), InvalidDefinition> {
    if rules.size.contains(hex) {
        Ok(())
    } else {
        Err(invalid(field(), format!("{hex} is off the map")))
    }
}

pub(crate) fn invalid(field: String, problem: String) -> InvalidDefinition {
    InvalidDefinition { field, problem }
}
