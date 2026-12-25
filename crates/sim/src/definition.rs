use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::num::{NonZeroU16, NonZeroU32};

use serde::{Deserialize, Serialize};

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
    Mine,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Yields {
    pub food: u32,
    pub production: u32,
    pub gold: u32,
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

    pub(crate) fn building_cost(&self, id: &str) -> Option<Quantity> {
        self.building_costs
            .get(id)
            .map(|cost| Quantity::whole(i64::from(cost.get())))
    }
}

impl WorldDefinition {
    pub(crate) fn validate(
        self,
        content: Content,
    ) -> Result<(Rules, Exploration, Effects), InvalidDefinition> {
        let mut rules = Rules {
            content,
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
