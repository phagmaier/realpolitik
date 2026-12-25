use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize, Serializer};

use crate::city::{City, WORK_RADIUS};
use crate::definition::{Rules, invalid, require_on_map};
use crate::{
    CityView, Delivery, Hex, InvalidDefinition, MapSize, Project, Quantity, ResearchView, Settler,
    Terrain, TileDefinition, UnitId,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActorId(pub u32);

impl Default for ActorId {
    fn default() -> Self {
        Self(1)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnitKind {
    Scout,
    Warrior,
    Settler,
    Worker,
}

impl UnitKind {
    pub(crate) fn allowance(self) -> u8 {
        match self {
            Self::Scout => 4,
            Self::Warrior | Self::Settler | Self::Worker => 3,
        }
    }

    pub(crate) fn same_slot(self, other: Self) -> bool {
        let civilian = |kind| matches!(kind, Self::Settler | Self::Worker);
        civilian(self) == civilian(other)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitDefinition {
    pub id: UnitId,
    pub owner: ActorId,
    pub kind: UnitKind,
    pub at: Hex,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Unit {
    pub id: UnitId,
    pub kind: UnitKind,
    pub at: Hex,
    pub movement: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct SeenTile {
    pub tile: TileDefinition,
    pub last_seen: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MapView {
    pub actor: ActorId,
    pub size: MapSize,
    pub units: Vec<Unit>,
    pub contacts: Vec<UnitDefinition>,
    pub visible: BTreeSet<Hex>,
    #[serde(serialize_with = "serialize_tiles")]
    pub tiles: BTreeMap<Hex, SeenTile>,
    pub rivers: BTreeSet<[Hex; 2]>,
}

impl MapView {
    pub(crate) fn workers(&self) -> u32 {
        self.units
            .iter()
            .filter(|unit| unit.kind == UnitKind::Worker)
            .count() as u32
    }
}

fn serialize_tiles<S: Serializer>(
    tiles: &BTreeMap<Hex, SeenTile>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.collect_seq(tiles.values())
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Observation {
    pub round: u32,
    pub gold: Quantity,
    pub workers: u32,
    pub research: ResearchView,
    pub projects: Vec<Project>,
    pub pending: VecDeque<Delivery>,
    pub cities: Vec<CityView>,
    pub map: MapView,
}

#[derive(Clone, Debug)]
pub(crate) struct Exploration {
    pub(crate) view: MapView,
    foreign: BTreeMap<Hex, Vec<UnitDefinition>>,
}

impl Exploration {
    pub(crate) fn new(
        rules: &Rules,
        actor: ActorId,
        settler: Settler,
        units: Vec<UnitDefinition>,
    ) -> Result<Self, InvalidDefinition> {
        let first = UnitDefinition {
            id: settler.id,
            owner: actor,
            kind: UnitKind::Settler,
            at: settler.at,
        };
        let mut ids = BTreeSet::new();
        let mut stacks = BTreeMap::<Hex, Vec<UnitDefinition>>::new();
        for (index, unit) in std::iter::once(first).chain(units).enumerate() {
            let field = |name| match index {
                0 => format!("settler.{name}"),
                i => format!("units[{}].{name}", i - 1),
            };
            if !ids.insert(unit.id) {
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
        }
        let mut owned = Vec::new();
        stacks.retain(|_, stack| {
            if stack[0].owner != actor {
                stack.sort_by_key(|unit| unit.id);
                return true;
            }
            owned.extend(stack.iter().map(|unit| Unit {
                id: unit.id,
                kind: unit.kind,
                at: unit.at,
                movement: unit.kind.allowance(),
            }));
            false
        });
        owned.sort_by_key(|unit| unit.id);
        let mut exploration = Self {
            view: MapView {
                actor,
                size: rules.size,
                units: owned,
                contacts: Vec::new(),
                visible: BTreeSet::new(),
                tiles: BTreeMap::new(),
                rivers: BTreeSet::new(),
            },
            foreign: stacks,
        };
        exploration.reveal(rules, &[], 1);
        Ok(exploration)
    }

    pub(crate) fn refresh(&mut self, round: u32, projects: &BTreeMap<UnitId, Project>) {
        for unit in &mut self.view.units {
            if !projects.contains_key(&unit.id) {
                unit.movement = unit.kind.allowance();
            }
        }
        for at in &self.view.visible {
            self.view.tiles.get_mut(at).unwrap().last_seen = round;
        }
    }

    pub(crate) fn reveal(&mut self, rules: &Rules, cities: &[City], round: u32) {
        let view = &mut self.view;
        view.visible.clear();
        for city in cities {
            view.visible
                .extend(rules.size.hexes_within(city.at, WORK_RADIUS));
        }
        for unit in &view.units {
            let radius = if unit.kind == UnitKind::Scout { 2 } else { 1 };
            for at in rules.size.hexes_within(unit.at, radius) {
                if at.distance(unit.at) <= 1
                    || rules.size.neighbors(unit.at).any(|via| {
                        via.distance(at) == 1
                            && !matches!(
                                rules.tile(via).terrain,
                                Terrain::Woodland | Terrain::Mountain
                            )
                    })
                {
                    view.visible.insert(at);
                }
            }
        }
        view.contacts.clear();
        for &at in &view.visible {
            if let Some(stack) = self.foreign.get(&at) {
                view.contacts.extend_from_slice(stack);
            }
            view.tiles.insert(
                at,
                SeenTile {
                    tile: rules.tile(at),
                    last_seen: round,
                },
            );
            for other in rules.size.neighbors(at) {
                if at < other
                    && view.visible.contains(&other)
                    && rules.rivers.contains(&[at, other])
                {
                    view.rivers.insert([at, other]);
                }
            }
        }
    }
}
