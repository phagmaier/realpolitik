use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::num::{NonZeroU16, NonZeroU32};

use serde::{Deserialize, Serialize};

use crate::content::{Amount, Kind, Resource, Source};
use crate::exploration::{ActorId, Exploration, UnitDefinition};
use crate::hex::{Hex, MapSize};
use crate::{Content, Effects, Quantity};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldDefinition {
    #[serde(default)]
    pub seed: u64,
    pub map: MapDefinition,
    pub city_center: Yields,
    pub buildings: Vec<BuildingDefinition>,
    #[serde(default)]
    pub sources: Vec<String>,
    #[serde(default)]
    pub rivals: Vec<RivalDefinition>,
    pub settler: Settler,
    #[serde(default)]
    pub actor: ActorId,
    #[serde(default)]
    pub units: Vec<UnitDefinition>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RivalDefinition {
    pub actor: ActorId,
    #[serde(default)]
    pub sources: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuildingDefinition {
    pub id: String,
    pub cost: NonZeroU32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct UnitId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
    pub(crate) tiles: BTreeMap<Hex, TileDefinition>,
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
    pub(crate) fn rules(&self, content: Content) -> Result<Rules, InvalidDefinition> {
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

        for (index, &tile) in self.map.tiles.iter().enumerate() {
            let field = || format!("map.tiles[{index}].at");
            require_on_map(&rules, tile.at, field)?;
            if rules.tiles.insert(tile.at, tile).is_some() {
                return Err(invalid(field(), format!("{} is listed twice", tile.at)));
            }
        }

        for (index, mut edge) in self.map.rivers.iter().copied().enumerate() {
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

        for (index, building) in self.buildings.iter().enumerate() {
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
            rules
                .building_costs
                .insert(building.id.clone(), building.cost);
        }
        Ok(rules)
    }

    pub(crate) fn starts(
        &self,
        rules: &Rules,
    ) -> Result<Vec<(Exploration, Effects)>, InvalidDefinition> {
        let seats = std::iter::once((self.actor, &self.sources))
            .chain(self.rivals.iter().map(|r| (r.actor, &r.sources)));
        let mut starts = Vec::new();
        let mut owners = BTreeMap::new();
        for (seat, (actor, sources)) in seats.enumerate() {
            if owners.insert(actor, seat).is_some() {
                return Err(invalid(
                    format!("rivals[{}].actor", seat - 1),
                    "duplicate actor".into(),
                ));
            }
            let mut effects = Effects::default();
            for (index, id) in sources.iter().enumerate() {
                effects
                    .acquire(&rules.content, id, None, 1)
                    .map_err(|problem| {
                        let prefix = if seat == 0 {
                            String::new()
                        } else {
                            format!("rivals[{}].", seat - 1)
                        };
                        invalid(format!("{prefix}sources[{index}]"), problem)
                    })?;
            }
            starts.push((Exploration::new(actor, rules.size), effects));
        }

        let first = UnitDefinition {
            owner: self.actor,
            id: self.settler.id,
            at: self.settler.at,
            kind: crate::UnitKind::Settler,
        };
        let mut ids = BTreeSet::new();
        let mut stacks = BTreeMap::<Hex, Vec<UnitDefinition>>::new();
        for (index, &unit) in std::iter::once(&first).chain(&self.units).enumerate() {
            let field = |name| match index {
                0 => format!("settler.{name}"),
                i => format!("units[{}].{name}", i - 1),
            };
            let Some(&seat) = owners.get(&unit.owner) else {
                return Err(invalid(field("owner"), "unknown actor".into()));
            };
            if !ids.insert((unit.owner, unit.id)) {
                return Err(invalid(
                    field("id"),
                    format!("unit {} is listed twice", unit.id.0),
                ));
            }
            require_on_map(rules, unit.at, || field("at"))?;
            if rules.tile(unit.at).terrain.land_cost().is_none() {
                return Err(invalid(field("at"), format!("{} is impassable", unit.at)));
            }
            let stack = stacks.entry(unit.at).or_default();
            if stack
                .iter()
                .any(|other| other.owner != unit.owner || other.kind.same_slot(unit.kind))
            {
                return Err(invalid(field("at"), format!("{} is occupied", unit.at)));
            }
            stack.push(unit);
            starts[seat].0.view.units.push(crate::Unit {
                id: unit.id,
                kind: unit.kind,
                at: unit.at,
                movement: unit.kind.allowance(),
            });
        }
        for (exploration, _) in &mut starts {
            exploration.view.units.sort_by_key(|unit| unit.id);
        }
        Ok(starts)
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
