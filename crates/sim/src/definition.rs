use std::collections::BTreeMap;
use std::fmt;
use std::num::{NonZeroU16, NonZeroU32};

use serde::{Deserialize, Serialize};

use crate::hex::Hex;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldDefinition {
    pub map: MapDefinition,
    pub city_center: Yields,
    pub buildings: Vec<BuildingDefinition>,
    pub settler: Settler,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapDefinition {
    pub columns: NonZeroU16,
    pub rows: NonZeroU16,
    pub tiles: Vec<TileDefinition>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TileDefinition {
    pub at: Hex,
    pub yields: Yields,
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
    columns: u16,
    rows: u16,
    tile_yields: BTreeMap<Hex, Yields>,
    pub(crate) city_center: Yields,
    building_costs: BTreeMap<String, NonZeroU32>,
}

impl Rules {
    pub(crate) fn contains(&self, hex: Hex) -> bool {
        hex.column < self.columns && hex.row < self.rows
    }

    pub(crate) fn yields_at(&self, hex: Hex) -> Yields {
        self.tile_yields.get(&hex).copied().unwrap_or_default()
    }

    pub(crate) fn hexes_within(&self, center: Hex, radius: u16) -> impl Iterator<Item = Hex> {
        let span = |middle: u16, limit: u16| {
            middle.saturating_sub(radius)..=middle.saturating_add(radius).min(limit - 1)
        };
        let rows = span(center.row, self.rows);
        span(center.column, self.columns)
            .flat_map(move |column| rows.clone().map(move |row| Hex { column, row }))
            .filter(move |hex| hex.distance(center) <= u32::from(radius))
    }

    pub(crate) fn building_cost(&self, id: &str) -> Option<i64> {
        self.building_costs
            .get(id)
            .map(|cost| i64::from(cost.get()))
    }
}

impl WorldDefinition {
    pub(crate) fn validate(self) -> Result<(Rules, Settler), InvalidDefinition> {
        let mut rules = Rules {
            columns: self.map.columns.get(),
            rows: self.map.rows.get(),
            tile_yields: BTreeMap::new(),
            city_center: self.city_center,
            building_costs: BTreeMap::new(),
        };

        for (index, tile) in self.map.tiles.into_iter().enumerate() {
            let field = || format!("map.tiles[{index}].at");
            require_on_map(&rules, tile.at, field)?;
            if rules.tile_yields.insert(tile.at, tile.yields).is_some() {
                return Err(invalid(field(), format!("{} is listed twice", tile.at)));
            }
        }

        for (index, building) in self.buildings.into_iter().enumerate() {
            let field = || format!("buildings[{index}].id");
            if building.id.is_empty() {
                return Err(invalid(field(), "must not be empty".to_owned()));
            }
            if rules.building_costs.contains_key(&building.id) {
                return Err(invalid(
                    field(),
                    format!("{:?} is listed twice", building.id),
                ));
            }
            rules.building_costs.insert(building.id, building.cost);
        }

        require_on_map(&rules, self.settler.at, || "settler.at".to_owned())?;
        Ok((rules, self.settler))
    }
}

fn require_on_map(
    rules: &Rules,
    hex: Hex,
    field: impl Fn() -> String,
) -> Result<(), InvalidDefinition> {
    if rules.contains(hex) {
        Ok(())
    } else {
        Err(invalid(field(), format!("{hex} is off the map")))
    }
}

fn invalid(field: String, problem: String) -> InvalidDefinition {
    InvalidDefinition { field, problem }
}
