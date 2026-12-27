mod climate;
mod cover;
mod grid;
mod homelands;
mod noise;
mod relief;
mod rivers;

use std::fmt;
use std::num::NonZeroU16;

use sim::{Hex, MapDefinition, MapSize, Terrain};

use grid::{Grid, regions};
use noise::Streams;

pub const ATTEMPTS: u32 = 20;
pub const CONTINENT_SIZE: usize = 120;
const CONTINENTS: std::ops::RangeInclusive<usize> = 2..=5;
const LARGEST_SHARE_PERCENT: usize = 65;

#[derive(Clone, Copy, Debug)]
pub struct Plan {
    pub size: MapSize,
    pub empires: usize,
    pub city_states: usize,
}

impl Plan {
    pub const STANDARD: Self = Self {
        size: MapSize {
            columns: NonZeroU16::new(80).unwrap(),
            rows: NonZeroU16::new(52).unwrap(),
        },
        empires: 8,
        city_states: 16,
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Homeland {
    pub start: Hex,
    pub sites: [Hex; homelands::SITES],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeneratedWorld {
    pub seed: u64,
    pub attempts: u32,
    pub map: MapDefinition,
    pub empires: Vec<Homeland>,
    pub city_states: Vec<Hex>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rule {
    Continents,
    Living,
    Sites,
    Spacing,
    Neighbors,
    CityStates,
}

impl fmt::Display for Rule {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str(match self {
            Self::Continents => "two to five continents, none with most of the land",
            Self::Living => "food and production around every start",
            Self::Sites => "three more city sites near every start",
            Self::Spacing => "starts that do not overlap",
            Self::Neighbors => "another empire within a walk of every start",
            Self::CityStates => "room for every city-state",
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unsolvable {
    pub seed: u64,
    pub attempts: u32,
    pub broken: Rule,
}

impl fmt::Display for Unsolvable {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        write!(
            formatter,
            "seed {}: no world in {} attempts; the closest one broke the rule: {}",
            self.seed, self.attempts, self.broken
        )
    }
}

impl std::error::Error for Unsolvable {}

pub fn landmasses(map: &MapDefinition) -> Vec<usize> {
    let size = MapSize {
        columns: map.columns,
        rows: map.rows,
    };
    let mut is_land = Grid::new(size, |_| false);
    for tile in &map.tiles {
        is_land[tile.at] = tile.terrain != Terrain::Coast;
    }
    let mut sizes: Vec<_> = regions(size, |at| is_land[at])
        .iter()
        .map(Vec::len)
        .collect();
    sizes.sort_unstable_by(|one, other| other.cmp(one));
    sizes
}

fn check_continents(map: &MapDefinition) -> Result<(), Rule> {
    let landmasses = landmasses(map);
    let land: usize = landmasses.iter().sum();
    let continents = landmasses.iter().filter(|&&size| size >= CONTINENT_SIZE);
    let is_shared = landmasses
        .first()
        .is_some_and(|&largest| largest * 100 <= land * LARGEST_SHARE_PERCENT);
    if CONTINENTS.contains(&continents.count()) && is_shared {
        Ok(())
    } else {
        Err(Rule::Continents)
    }
}

fn attempt(plan: Plan, streams: Streams) -> Result<GeneratedWorld, Rule> {
    let size = plan.size;
    let relief = relief::raise(size, streams);
    let weather = climate::form(size, &relief, streams);
    let rivers = rivers::run(size, &relief, &weather, streams);
    let tiles = cover::cover(size, relief, &weather, &rivers, streams);
    let map = MapDefinition {
        columns: size.columns,
        rows: size.rows,
        tiles,
        rivers,
    };
    check_continents(&map)?;
    let mut listed = map.tiles.iter();
    let tiles = Grid::new(size, |_| *listed.next().expect("one tile per hex"));
    let placed = homelands::place(plan, &tiles, streams)?;
    Ok(GeneratedWorld {
        seed: streams.seed,
        attempts: streams.attempt,
        map,
        empires: placed.empires,
        city_states: placed.city_states,
    })
}

pub fn generate(plan: Plan, seed: u64) -> Result<GeneratedWorld, Unsolvable> {
    let mut broken = Rule::Continents;
    for number in 1..=ATTEMPTS {
        let streams = Streams {
            seed,
            attempt: number,
        };
        match attempt(plan, streams) {
            Ok(world) => return Ok(world),
            Err(rule) => broken = broken.max(rule),
        }
    }
    Err(Unsolvable {
        seed,
        attempts: ATTEMPTS,
        broken,
    })
}
