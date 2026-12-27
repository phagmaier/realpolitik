use std::collections::BTreeSet;

use sim::{Climate, Feature, Hex, MapSize, Terrain, TileDefinition, Yields};

use crate::climate::Weather;
use crate::grid::{everywhere, highest};
use crate::noise::Streams;
use crate::relief::{Relief, percent};
use crate::rivers::Bank;

const WOODLAND_PERCENT: usize = 23;
const MARSH_PERCENT: usize = 3;
const GROVE_WIDTH: i64 = 4;
const DESERT_PER_OASIS: usize = 18;
const OASIS_SPACING: u32 = 3;

fn grow_woodland(size: MapSize, relief: &mut Relief, weather: &Weather, streams: Streams) {
    let groves = streams.noise("groves");
    let is_land = |at: &Hex| relief.terrain[*at] != Terrain::Coast;
    let land = everywhere(size).filter(is_land).count();
    let fertile = everywhere(size).filter(|&at| {
        relief.terrain[at] == Terrain::Plain && weather.climate[at] != Climate::Desert
    });
    let trees = highest(fertile, percent(land, WOODLAND_PERCENT), |at| {
        let thicker = match weather.climate[at] {
            Climate::Tropical => 150,
            Climate::Steppe => -150,
            _ => 0,
        };
        3 * groves.at(at, GROVE_WIDTH, 2) + weather.rain[at] + thicker
    });
    for at in trees {
        relief.terrain[at] = Terrain::Woodland;
    }
}

struct Features {
    marshes: BTreeSet<Hex>,
    floodplains: BTreeSet<Hex>,
    oases: BTreeSet<Hex>,
}

fn find_features(
    size: MapSize,
    relief: &Relief,
    weather: &Weather,
    rivers: &[Bank],
    streams: Streams,
) -> Features {
    let riverside: BTreeSet<_> = rivers.iter().flatten().copied().collect();
    let is_plain = |at: Hex| relief.terrain[at] == Terrain::Plain;
    let is_shore = |at| {
        size.neighbors(at)
            .any(|beside| relief.terrain[beside] == Terrain::Coast)
    };
    let desert = |at: Hex| is_plain(at) && weather.climate[at] == Climate::Desert;
    let land = everywhere(size)
        .filter(|&at| relief.terrain[at] != Terrain::Coast)
        .count();
    let soggy = everywhere(size).filter(|&at| {
        let is_wet = matches!(weather.climate[at], Climate::Temperate | Climate::Tropical);
        is_plain(at) && is_wet && riverside.contains(&at)
    });
    let marshes = highest(soggy, percent(land, MARSH_PERCENT), |at| weather.rain[at]);
    let floodplains = riverside.iter().copied().filter(|&at| desert(at)).collect();
    let mut dry: Vec<_> = everywhere(size)
        .filter(|&at| desert(at) && !riverside.contains(&at) && !is_shore(at))
        .collect();
    streams.dice("oases").shuffle(&mut dry);
    let mut oases = BTreeSet::new();
    let wanted = dry.len().div_ceil(DESERT_PER_OASIS);
    for at in dry {
        let is_apart = oases
            .iter()
            .all(|other: &Hex| other.distance(at) >= OASIS_SPACING);
        if oases.len() < wanted && is_apart {
            oases.insert(at);
        }
    }
    Features {
        marshes: marshes.into_iter().collect(),
        floodplains,
        oases,
    }
}

fn yields(terrain: Terrain, climate: Climate, feature: Option<Feature>, is_shore: bool) -> Yields {
    let (food, production, gold) = match (terrain, climate) {
        (Terrain::Mountain, _) => (0, 0, 0),
        (Terrain::Coast, _) => (1, 0, u32::from(is_shore)),
        (Terrain::Plain, Climate::Temperate) => (2, 0, 0),
        (Terrain::Plain, Climate::Tropical) => (1, 0, 1),
        (Terrain::Plain, Climate::Steppe) => (1, 1, 0),
        (Terrain::Plain, Climate::Desert) => (0, 0, 0),
        (Terrain::Plain, Climate::Cold) => (1, 0, 0),
        (Terrain::Hill, Climate::Tropical) => (1, 1, 0),
        (Terrain::Hill, Climate::Desert | Climate::Cold) => (0, 1, 0),
        (Terrain::Hill, _) => (0, 2, 0),
        (Terrain::Woodland, Climate::Tropical) => (2, 0, 0),
        (Terrain::Woodland, _) => (1, 1, 0),
    };
    let (more_food, more_gold) = match feature {
        Some(Feature::Marsh) => (1, 0),
        Some(Feature::Floodplain) => (3, 0),
        Some(Feature::Oasis) => (2, 1),
        None => (0, 0),
    };
    Yields {
        food: food + more_food,
        production,
        gold: gold + more_gold,
        ..Yields::default()
    }
}

pub(crate) fn cover(
    size: MapSize,
    mut relief: Relief,
    weather: &Weather,
    rivers: &[Bank],
    streams: Streams,
) -> Vec<TileDefinition> {
    grow_woodland(size, &mut relief, weather, streams);
    let features = find_features(size, &relief, weather, rivers, streams);
    everywhere(size)
        .map(|at| {
            let feature = if features.marshes.contains(&at) {
                Some(Feature::Marsh)
            } else if features.floodplains.contains(&at) {
                Some(Feature::Floodplain)
            } else if features.oases.contains(&at) {
                Some(Feature::Oasis)
            } else {
                None
            };
            let (terrain, climate) = (relief.terrain[at], weather.climate[at]);
            let is_shore = size
                .neighbors(at)
                .any(|beside| relief.terrain[beside] != Terrain::Coast);
            TileDefinition {
                at,
                terrain,
                climate,
                feature,
                yields: yields(terrain, climate, feature, is_shore),
                improvement: None,
                resource: None,
                road: None,
            }
        })
        .collect()
}
