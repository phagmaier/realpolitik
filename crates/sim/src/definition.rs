use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::num::{NonZeroU16, NonZeroU32};

use serde::{Deserialize, Serialize};

use crate::exploration::{ActorId, Exploration, UnitDefinition};
use crate::hex::{Hex, MapSize};
use crate::naming::Naming;
use crate::passage::check_rights;
use crate::{
    CITY_SPACING, CityId, Content, Effects, Improved, Improvement, LinkDefinition, LinkId,
    PassageRight, Refusal, Resource, Rulebook,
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
pub struct MapDefinition {
    pub columns: NonZeroU16,
    pub rows: NonZeroU16,
    pub tiles: Vec<TileDefinition>,
    #[serde(default)]
    pub rivers: Vec<[Hex; 2]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<LinkDefinition>,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resource: Option<Resource>,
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
    pub(crate) improved: BTreeMap<Hex, Improvement>,
    pub(crate) links: BTreeMap<LinkId, LinkDefinition>,
    pub(crate) book: Rulebook,
}

impl Rules {
    pub(crate) fn tile(&self, at: Hex) -> TileDefinition {
        self.tiles.get(&at).copied().unwrap_or(TileDefinition {
            at,
            terrain: Terrain::Plain,
            yields: Yields::default(),
            improvement: None,
            resource: None,
        })
    }

    pub(crate) fn improve(&mut self, change: Improved) -> Result<(), Refusal> {
        let Improved { at, improvement } = change;
        let tile = self.book.improved(self.tile(at), improvement)?;
        self.tiles.insert(at, tile);
        self.improved.insert(at, improvement);
        Ok(())
    }
}

impl WorldDefinition {
    pub(crate) fn rules(&self, content: Content) -> Result<Rules, InvalidDefinition> {
        let mut rules = Rules {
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
            links: BTreeMap::new(),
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

        self.add_links(&mut rules)?;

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

    pub(crate) fn seats(&self) -> impl Iterator<Item = ActorId> {
        std::iter::once(self.actor).chain(self.rivals.iter().map(|rival| rival.actor))
    }

    fn add_links(&self, rules: &mut Rules) -> Result<(), InvalidDefinition> {
        let is_seat = |actor| self.seats().any(|seat| seat == actor);
        for (index, link) in self.map.links.iter().enumerate() {
            let field = |name: &str| format!("map.links[{index}].{name}");
            if link.id.0.is_empty() {
                return Err(invalid(field("id"), "missing".into()));
            }
            for (end, &at) in link.ends.iter().enumerate() {
                require_on_map(rules, at, || field(&format!("ends[{end}]")))?;
            }
            if link.ends[0] == link.ends[1] {
                let problem = "a link joins two different places";
                return Err(invalid(field("ends"), problem.into()));
            }
            if link.controller.is_some_and(|actor| !is_seat(actor)) {
                return Err(invalid(field("controller"), "unknown actor".into()));
            }
            if rules.links.insert(link.id.clone(), link.clone()).is_some() {
                return Err(invalid(
                    field("id"),
                    format!("{:?} is listed twice", link.id.0),
                ));
            }
        }
        let field = |index, name| format!("passage_rights[{index}].{name}");
        check_rights(&self.passage_rights, rules, is_seat)
            .map_err(|(index, name, problem)| invalid(field(index, name), problem))?;
        for (index, right) in self.passage_rights.iter().enumerate() {
            if right.until.is_some_and(|end| end <= 1) {
                let problem = "a right that ends must last through round 1";
                return Err(invalid(field(index, "until"), problem.into()));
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
            let earlier = &self.cities[..index];
            if earlier
                .iter()
                .any(|other| other.at.distance(city.at) < CITY_SPACING)
            {
                return Err(invalid(field("at"), Refusal::TooClose.to_string()));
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
                effects
                    .acquire(&rules.book.content, id, None, 1)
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
