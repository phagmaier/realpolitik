use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::num::{NonZeroU16, NonZeroU32};

use serde::{Deserialize, Serialize};

use crate::exploration::{ActorId, Exploration, UnitDefinition};
use crate::hex::{Hex, MapSize};
use crate::naming::Naming;
use crate::{
    CITY_SPACING, CityId, Content, Effects, Improved, Improvement, NaturalWonder, PassageRight,
    Refusal, Resource, RoadCondition, Rulebook, WORK_RADIUS,
};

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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub city_states: Vec<CityStateDefinition>,
    pub settler: Settler,
    #[serde(default)]
    pub actor: ActorId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub civilization: Option<String>,
    #[serde(default)]
    pub units: Vec<UnitDefinition>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cities: Vec<CityDefinition>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub passage_rights: Vec<PassageRight>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CityDefinition {
    pub owner: ActorId,
    pub at: Hex,
    #[serde(default = "one_citizen")]
    pub population: NonZeroU16,
    #[serde(default)]
    pub buildings: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub land: Vec<Hex>,
}

impl CityDefinition {
    pub fn new(owner: ActorId, at: Hex) -> Self {
        Self {
            owner,
            at,
            population: one_citizen(),
            buildings: Vec::new(),
            land: Vec::new(),
        }
    }
}

fn one_citizen() -> NonZeroU16 {
    NonZeroU16::MIN
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RivalDefinition {
    pub actor: ActorId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub civilization: Option<String>,
    #[serde(default)]
    pub computer: bool,
    #[serde(default)]
    pub sources: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CityStateDefinition {
    pub actor: ActorId,
    pub identity: String,
    #[serde(default)]
    pub computer: bool,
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
    #[serde(default, skip_serializing_if = "Climate::is_temperate")]
    pub climate: Climate,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feature: Option<Feature>,
    #[serde(default)]
    pub yields: Yields,
    pub improvement: Option<Improvement>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resource: Option<Resource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wonder: Option<NaturalWonder>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ruins: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub road: Option<RoadCondition>,
}

impl TileDefinition {
    pub fn plain(at: Hex) -> Self {
        Self {
            at,
            terrain: Terrain::Plain,
            climate: Climate::Temperate,
            feature: None,
            yields: Yields::default(),
            improvement: None,
            resource: None,
            wonder: None,
            ruins: false,
            road: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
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
    pub(crate) fn blocks_sight(self) -> bool {
        matches!(self, Self::Woodland | Self::Mountain)
    }

    pub fn land_cost(self) -> Option<u8> {
        match self {
            Self::Plain => Some(1),
            Self::Hill | Self::Woodland => Some(2),
            Self::Mountain | Self::Coast => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Climate {
    #[default]
    Temperate,
    Tropical,
    Steppe,
    Desert,
    Cold,
}

impl Climate {
    fn is_temperate(&self) -> bool {
        *self == Self::Temperate
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Feature {
    Marsh,
    Floodplain,
    Oasis,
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
    pub(crate) seed: u64,
    pub(crate) size: MapSize,
    pub(crate) tiles: BTreeMap<Hex, TileDefinition>,
    pub(crate) rivers: BTreeSet<[Hex; 2]>,
    pub(crate) improved: BTreeMap<Hex, Improvement>,
    pub(crate) searched_ruins: BTreeSet<Hex>,
    pub(crate) book: Rulebook,
}

impl Rules {
    pub(crate) fn tile(&self, at: Hex) -> TileDefinition {
        let listed = self.tiles.get(&at).copied();
        listed.unwrap_or(TileDefinition::plain(at))
    }

    pub(crate) fn improve(&mut self, change: Improved) -> Result<(), Refusal> {
        let Improved { at, improvement } = change;
        let tile = self.book.improved(self.tile(at), improvement)?;
        self.tiles.insert(at, tile);
        if !self.book.is_road(improvement) {
            self.improved.insert(at, improvement);
        }
        Ok(())
    }

    pub(crate) fn empty_ruins(&mut self, at: Hex) -> bool {
        let tile = self.tile(at);
        if tile.ruins {
            let emptied = TileDefinition {
                ruins: false,
                ..tile
            };
            self.tiles.insert(at, emptied);
            self.searched_ruins.insert(at);
        }
        tile.ruins
    }

    pub(crate) fn roads(&self) -> impl Iterator<Item = (Hex, RoadCondition)> {
        let tiles = self.tiles.values();
        tiles.filter_map(|tile| Some((tile.at, tile.road?)))
    }

    pub(crate) fn roads_beside(&self, at: Hex) -> impl Iterator<Item = Hex> {
        let beside = self.size.neighbors(at);
        beside.filter(|&next| self.tile(next).road.is_some())
    }

    pub(crate) fn set_road(&mut self, at: Hex, road: Option<RoadCondition>) {
        let tile = TileDefinition {
            road,
            ..self.tile(at)
        };
        self.tiles.insert(at, tile);
    }
}

impl WorldDefinition {
    pub(crate) fn rules(&self, content: Content) -> Result<Rules, InvalidDefinition> {
        let mut rules = Rules {
            seed: self.seed,
            book: Rulebook {
                content,
                city_center: self.city_center,
                building_costs: BTreeMap::new(),
            },
            size: MapSize {
                columns: self.map.columns,
                rows: self.map.rows,
            },
            tiles: BTreeMap::new(),
            rivers: BTreeSet::new(),
            improved: BTreeMap::new(),
            searched_ruins: BTreeSet::new(),
        };

        for (index, &tile) in self.map.tiles.iter().enumerate() {
            let field = || format!("map.tiles[{index}].at");
            require_on_map(&rules, tile.at, field)?;
            if rules.tiles.insert(tile.at, tile).is_some() {
                return Err(invalid(field(), format!("{} is listed twice", tile.at)));
            }
            rules.book.check_improvement(&tile).map_err(|refusal| {
                invalid(
                    format!("map.tiles[{index}].improvement"),
                    refusal.to_string(),
                )
            })?;
            rules
                .book
                .check_resource(&tile)
                .map_err(|problem| invalid(format!("map.tiles[{index}].resource"), problem))?;
            rules
                .book
                .check_wonder(&tile)
                .map_err(|problem| invalid(format!("map.tiles[{index}].wonder"), problem))?;
            rules
                .book
                .check_ruins(&tile)
                .map_err(|problem| invalid(format!("map.tiles[{index}].ruins"), problem))?;
            if tile.feature.is_some() && tile.terrain != Terrain::Plain {
                let field = format!("map.tiles[{index}].feature");
                return Err(invalid(field, "only a plain can have one".into()));
            }
            if tile.road.is_some() && tile.terrain.land_cost().is_none() {
                let field = format!("map.tiles[{index}].road");
                return Err(invalid(field, "no road can cross it".into()));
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
            if !rules.book.content.is_building(&building.id) {
                return Err(invalid(
                    field(),
                    format!("unknown building {:?}", building.id),
                ));
            }
            if rules.book.building_costs.contains_key(&building.id) {
                return Err(invalid(
                    field(),
                    format!("{:?} is listed twice", building.id),
                ));
            }
            rules
                .book
                .building_costs
                .insert(building.id.clone(), building.cost);
        }
        Ok(rules)
    }

    pub fn seats(&self) -> impl Iterator<Item = ActorId> {
        let rivals = self.rivals.iter().map(|rival| rival.actor);
        let city_states = self.city_states.iter().map(|state| state.actor);
        std::iter::once(self.actor).chain(rivals).chain(city_states)
    }

    pub(crate) fn city_state_seats(&self) -> BTreeSet<ActorId> {
        self.city_states.iter().map(|state| state.actor).collect()
    }

    pub fn computer_seats(&self) -> impl Iterator<Item = ActorId> {
        let rivals = self.rivals.iter();
        let rivals = rivals.filter(|rival| rival.computer);
        let city_states = self.city_states.iter();
        let city_states = city_states.filter(|state| state.computer);
        rivals
            .map(|rival| rival.actor)
            .chain(city_states.map(|state| state.actor))
    }

    fn check_city_states(&self, content: &Content) -> Result<(), InvalidDefinition> {
        for (index, state) in self.city_states.iter().enumerate() {
            let field = |name: &str| format!("city_states[{index}].{name}");
            let id = &state.identity;
            if content.city_state(id).is_none() {
                return Err(invalid(
                    field("identity"),
                    format!("unknown city-state {id:?}"),
                ));
            }
            let mut earlier = self.city_states[..index].iter();
            if earlier.any(|other| other.identity == *id) {
                return Err(invalid(
                    field("identity"),
                    format!("{id:?} is listed twice"),
                ));
            }
            let cities = self.cities.iter().filter(|city| city.owner == state.actor);
            if cities.count() != 1 {
                return Err(invalid(
                    field("actor"),
                    "a city-state needs exactly one city".into(),
                ));
            }
        }
        Ok(())
    }

    fn add_cities(
        &self,
        rules: &Rules,
        seats: &BTreeMap<ActorId, usize>,
        starts: &mut [(Exploration, Effects)],
    ) -> Result<(), InvalidDefinition> {
        for (index, city) in self.cities.iter().enumerate() {
            let field = |name: &str| format!("cities[{index}].{name}");
            let Some(&seat) = seats.get(&city.owner) else {
                return Err(invalid(field("owner"), "unknown actor".into()));
            };
            require_on_map(rules, city.at, || field("at"))?;
            if rules.tile(city.at).terrain.land_cost().is_none() {
                return Err(invalid(field("at"), format!("{} is impassable", city.at)));
            }
            if rules.tile(city.at).ruins {
                return Err(invalid(field("at"), "a city cannot start on ruins".into()));
            }
            let earlier = &self.cities[..index];
            if earlier
                .iter()
                .any(|other| other.at.distance(city.at) < CITY_SPACING)
            {
                return Err(invalid(field("at"), Refusal::TooClose.to_string()));
            }
            for (number, &at) in city.land.iter().enumerate() {
                let field = || field(&format!("land[{number}]"));
                require_on_map(rules, at, field)?;
                if !(2..=u32::from(WORK_RADIUS)).contains(&at.distance(city.at)) {
                    let problem = format!("{at} is not two or three hexes from the city");
                    return Err(invalid(field(), problem));
                }
                let taken = self.cities.iter().any(|other| other.at.distance(at) <= 1)
                    || earlier.iter().any(|other| other.land.contains(&at))
                    || city.land[..number].contains(&at);
                if taken {
                    return Err(invalid(field(), format!("{at} is owned already")));
                }
            }
            let before = earlier.iter().filter(|other| other.owner == city.owner);
            let id = CityId(before.count() as u32 + 1);
            for (number, building) in city.buildings.iter().enumerate() {
                let field = || field(&format!("buildings[{number}]"));
                if city.buildings[..number].contains(building) {
                    return Err(invalid(field(), format!("{building:?} is listed twice")));
                }
                let effects = &mut starts[seat].1;
                effects
                    .acquire(&rules.book.content, building, Some(id), 1)
                    .map_err(|problem| invalid(field(), problem))?;
            }
        }
        Ok(())
    }

    pub(crate) fn naming(&self, content: &Content) -> Result<Vec<Naming>, InvalidDefinition> {
        self.check_city_states(content)?;
        let seats: Vec<_> = std::iter::once(&self.civilization)
            .chain(self.rivals.iter().map(|rival| &rival.civilization))
            .map(Option::as_deref)
            .collect();
        for (seat, chosen) in seats.iter().enumerate() {
            if let Some(id) = chosen
                && content.civilization(id).is_none()
            {
                let field = match seat {
                    0 => "civilization".into(),
                    seat => format!("rivals[{}].civilization", seat - 1),
                };
                return Err(invalid(field, format!("unknown civilization {id:?}")));
            }
        }
        let all = content.civilizations().map(|(id, _)| id);
        let unchosen = all.clone().filter(|&id| !seats.contains(&Some(id)));
        let mut next = unchosen.chain(all.cycle());
        let seats: Vec<_> = seats
            .iter()
            .map(|chosen| chosen.unwrap_or_else(|| next.next().expect("validated content")))
            .collect();
        let sharing = |seats: &[&str], id| seats.iter().filter(|&&other| other == id).count();
        Ok(seats
            .iter()
            .enumerate()
            .map(|(seat, id)| {
                let civilization = content.civilization(id).expect("checked above");
                let share = sharing(&seats[..seat], *id);
                Naming::new(self.seed, id, civilization, share, sharing(&seats, *id))
            })
            .chain(self.city_states.iter().map(|state| {
                let id = &state.identity;
                Naming::of_city_state(id, content.city_state(id).expect("checked above"))
            }))
            .collect())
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
                let acquired = if effects.has(id) {
                    Err(format!("{id:?} is listed twice"))
                } else {
                    effects.acquire(&rules.book.content, id, None, 1)
                };
                acquired.map_err(|problem| {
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
        for (index, state) in self.city_states.iter().enumerate() {
            if owners.insert(state.actor, starts.len()).is_some() {
                let field = format!("city_states[{index}].actor");
                return Err(invalid(field, "duplicate actor".into()));
            }
            starts.push((
                Exploration::new(state.actor, rules.size),
                Effects::of_city_state(&state.identity),
            ));
        }
        self.add_cities(rules, &owners, &mut starts)?;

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
            let is_settler = unit.kind == crate::UnitKind::Settler;
            if is_settler && rules.book.is_city_state(&starts[seat].1) {
                return Err(invalid(field("kind"), Refusal::OneCity.to_string()));
            }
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
            if rules.tile(unit.at).ruins {
                return Err(invalid(field("at"), "a unit cannot start on ruins".into()));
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
                supplied_by: None,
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
