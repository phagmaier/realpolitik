use std::collections::BTreeMap;
use std::fmt;
use std::num::{NonZeroU16, NonZeroU32};

use serde::{Deserialize, Serialize};

use crate::hex::Hex;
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
    pub improvement: Option<Improvement>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Improvement {
    Mine,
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
    tile_yields: BTreeMap<Hex, (Yields, Option<Improvement>)>,
    pub(crate) content: Content,
    pub(crate) city_center: Yields,
    building_costs: BTreeMap<String, NonZeroU32>,
}

impl Rules {
    pub(crate) fn contains(&self, hex: Hex) -> bool {
        hex.column < self.columns && hex.row < self.rows
    }

    pub(crate) fn yields_at(&self, hex: Hex) -> (Yields, Option<Improvement>) {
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
    ) -> Result<(Rules, Settler, Effects), InvalidDefinition> {
        let mut rules = Rules {
            content,
            columns: self.map.columns.get(),
            rows: self.map.rows.get(),
            tile_yields: BTreeMap::new(),
            city_center: self.city_center,
            building_costs: BTreeMap::new(),
        };

        for (index, tile) in self.map.tiles.into_iter().enumerate() {
            let field = || format!("map.tiles[{index}].at");
            require_on_map(&rules, tile.at, field)?;
            if rules
                .tile_yields
                .insert(tile.at, (tile.yields, tile.improvement))
                .is_some()
            {
                return Err(invalid(field(), format!("{} is listed twice", tile.at)));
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
        require_on_map(&rules, self.settler.at, || "settler.at".to_owned())?;
        Ok((rules, self.settler, effects))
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
