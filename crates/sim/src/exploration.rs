use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

use serde::{Deserialize, Serialize, Serializer};

use crate::city::{City, WORK_RADIUS};
use crate::definition::Rules;
use crate::network::{Network, Paved};
use crate::passage::Rights;
use crate::research::Discoveries;
use crate::{
    Census, CityId, CityView, Delivery, Effects, GoldenAge, Happiness, Hex, KnownLink, KnownRight,
    MapSize, Moves, Project, Quantity, ResearchView, TileDefinition, UnitId, Upkeep,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ActorId(pub u32);

impl Default for ActorId {
    fn default() -> Self {
        Self(1)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnitKind {
    Scout,
    Warrior,
    Swordsman,
    Settler,
    Worker,
}

impl UnitKind {
    pub const EXPLORERS: [Self; 2] = [Self::Scout, Self::Warrior];

    pub fn allowance(self) -> Moves {
        Moves::whole(match self {
            Self::Scout => 4,
            Self::Warrior | Self::Swordsman | Self::Settler | Self::Worker => 3,
        })
    }

    fn sight(self) -> u16 {
        match self {
            Self::Scout => 2,
            Self::Warrior | Self::Swordsman | Self::Settler | Self::Worker => 1,
        }
    }

    pub fn same_slot(self, other: Self) -> bool {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unit {
    pub id: UnitId,
    pub kind: UnitKind,
    pub at: Hex,
    pub movement: Moves,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supplied_by: Option<CityId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeenTile {
    pub tile: TileDefinition,
    pub last_seen: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foreign_owner: Option<ActorId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foreign_city: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MapView {
    pub actor: ActorId,
    pub size: MapSize,
    pub units: Vec<Unit>,
    pub contacts: Vec<UnitDefinition>,
    pub borders: Vec<(Hex, ActorId)>,
    pub blocked_sites: BTreeSet<Hex>,
    pub visible: BTreeSet<Hex>,
    #[serde(serialize_with = "serialize_tiles")]
    pub tiles: BTreeMap<Hex, SeenTile>,
    pub rivers: BTreeSet<[Hex; 2]>,
}

fn sight(
    size: MapSize,
    from: Hex,
    kind: UnitKind,
    opaque: impl Fn(Hex) -> bool,
) -> impl Iterator<Item = Hex> {
    size.hexes_within(from, kind.sight()).filter(move |at| {
        at.distance(from) <= 1
            || size
                .neighbors(from)
                .any(|via| via.distance(*at) == 1 && !opaque(via))
    })
}

impl MapView {
    pub fn sight_from(&self, at: Hex, kind: UnitKind) -> impl Iterator<Item = Hex> {
        sight(self.size, at, kind, |via| {
            self.tiles
                .get(&via)
                .is_some_and(|seen| seen.tile.terrain.blocks_sight())
        })
    }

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
    pub upkeep: Upkeep,
    pub workers: u32,
    pub effects: Effects,
    pub research: ResearchView,
    pub discoveries: Discoveries,
    pub civilizations: BTreeMap<ActorId, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub city_states: BTreeMap<ActorId, String>,
    pub projects: Vec<Project>,
    pub pending: VecDeque<Delivery>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub census: Option<Census>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub happiness: Option<Happiness>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub golden_age: Option<GoldenAge>,
    pub cities: Vec<CityView>,
    pub links: Arc<[KnownLink]>,
    pub passage_rights: Vec<KnownRight>,
    pub map: MapView,
    #[serde(skip)]
    pub(crate) network: Arc<Network>,
    #[serde(skip)]
    pub(crate) rights: Rights,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "MapView", deny_unknown_fields)]
struct RememberedMap {
    actor: ActorId,
    size: MapSize,
    units: Vec<Unit>,
    #[serde(
        serialize_with = "serialize_tiles",
        deserialize_with = "deserialize_tiles"
    )]
    tiles: BTreeMap<Hex, SeenTile>,
    rivers: BTreeSet<[Hex; 2]>,
    #[serde(skip)]
    contacts: Vec<UnitDefinition>,
    #[serde(skip)]
    borders: Vec<(Hex, ActorId)>,
    #[serde(skip)]
    blocked_sites: BTreeSet<Hex>,
    #[serde(skip)]
    visible: BTreeSet<Hex>,
}

fn deserialize_tiles<'de, D: serde::Deserializer<'de>>(
    de: D,
) -> Result<BTreeMap<Hex, SeenTile>, D::Error> {
    let mut tiles = BTreeMap::new();
    for seen in Vec::<SeenTile>::deserialize(de)? {
        let at = seen.tile.at;
        if tiles.insert(at, seen).is_some() {
            let problem = format!("remembered land at {at} is listed twice");
            return Err(serde::de::Error::custom(problem));
        }
    }
    Ok(tiles)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Exploration {
    #[serde(with = "RememberedMap")]
    pub(crate) view: MapView,
    pub(crate) met: BTreeSet<ActorId>,
    #[serde(skip)]
    pub(crate) network: Arc<Network>,
}

impl Exploration {
    pub(crate) fn new(actor: ActorId, size: MapSize) -> Self {
        Self {
            view: MapView {
                actor,
                size,
                units: Vec::new(),
                contacts: Vec::new(),
                borders: Vec::new(),
                blocked_sites: BTreeSet::new(),
                visible: BTreeSet::new(),
                tiles: BTreeMap::new(),
                rivers: BTreeSet::new(),
            },
            met: BTreeSet::new(),
            network: Arc::default(),
        }
    }

    pub(crate) fn remembered_road(&self, at: Hex, cities: &[City]) -> Option<Paved> {
        let seen = self.view.tiles.get(&at)?;
        let condition = seen.tile.road?;
        let own = cities.iter().find(|city| city.holds(at));
        Some(Paved {
            owner: own.map(|_| self.view.actor).or(seen.foreign_owner),
            is_center: own.is_some_and(|city| city.at == at) || seen.foreign_city.is_some(),
            condition,
        })
    }

    pub(crate) fn map_everything_remembered(&mut self, cities: &[City]) {
        let hexes = self.view.tiles.keys();
        let roads = hexes.filter_map(|&at| Some((at, self.remembered_road(at, cities)?)));
        self.network = Arc::new(Network::derive(roads.collect()));
    }

    pub(crate) fn unmapped_roads<'a>(
        &self,
        hexes: impl IntoIterator<Item = &'a Hex>,
        cities: &[City],
    ) -> Vec<(Hex, Option<Paved>)> {
        hexes
            .into_iter()
            .map(|&at| (at, self.remembered_road(at, cities)))
            .filter(|&(at, road)| self.network.road(at) != road)
            .collect()
    }

    pub(crate) fn map_roads(&mut self, changes: &[(Hex, Option<Paved>)]) {
        for &(at, road) in changes {
            Arc::make_mut(&mut self.network).set(at, road);
        }
    }

    pub(crate) fn refresh(&mut self, projects: &BTreeMap<UnitId, Project>) {
        for unit in &mut self.view.units {
            if !projects.contains_key(&unit.id) {
                unit.movement = unit.kind.allowance();
            }
        }
    }

    pub(crate) fn update_sight(&mut self, rules: &Rules, cities: &[City]) {
        let view = &mut self.view;
        view.visible.clear();
        for city in cities {
            view.visible
                .extend(rules.size.hexes_within(city.at, WORK_RADIUS));
        }
        for unit in &view.units {
            view.visible
                .extend(sight(rules.size, unit.at, unit.kind, |via| {
                    rules.tile(via).terrain.blocks_sight()
                }));
        }
    }

    pub(crate) fn reveal(&mut self, rules: &Rules, round: u32) {
        let view = &mut self.view;
        view.contacts.clear();
        view.borders.clear();
        view.blocked_sites.clear();
        for &at in &view.visible {
            view.tiles.insert(
                at,
                SeenTile {
                    tile: rules.tile(at),
                    last_seen: round,
                    foreign_owner: None,
                    foreign_city: None,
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
