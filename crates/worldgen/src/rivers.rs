use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use sim::{Climate, Hex, MapSize, Terrain};

use crate::climate::Weather;
use crate::grid::everywhere;
use crate::noise::Streams;
use crate::relief::Relief;

const RIVER_FLOW: i64 = 210;
const SHORTEST: usize = 4;
const HILL_RISE: i64 = 160;
const MOUNTAIN_RISE: i64 = 420;
const BUMP_WIDTH: i64 = 3;

pub(crate) type Bank = [Hex; 2];
type Corner = [Hex; 3];

struct Reach {
    from: Corner,
    toward: Corner,
    banks: Bank,
}

fn corner(banks: Bank, third: Hex) -> Corner {
    let mut corner = [banks[0], banks[1], third];
    corner.sort_unstable();
    corner
}

fn shared_neighbors(size: MapSize, [one, other]: Bank) -> impl Iterator<Item = Hex> {
    size.neighbors(one)
        .filter(move |third| third.distance(other) == 1)
}

fn drainage(size: MapSize, relief: &Relief, streams: Streams) -> Vec<Reach> {
    let bumps = streams.noise("bumps");
    let is_sea = |at: Hex| relief.terrain[at] == Terrain::Coast;
    let rise = |at: Hex| {
        let rise = match relief.terrain[at] {
            Terrain::Mountain => MOUNTAIN_RISE,
            Terrain::Hill => HILL_RISE,
            _ => 0,
        };
        relief.height[at] + rise + bumps.at(at, BUMP_WIDTH, 1) / 4
    };
    let mut ways: BTreeMap<Corner, Vec<(Corner, Bank)>> = BTreeMap::new();
    for one in everywhere(size).filter(|&at| !is_sea(at)) {
        for other in size.neighbors(one).filter(|&at| one < at && !is_sea(at)) {
            let banks = [one, other];
            let ends: Vec<_> = shared_neighbors(size, banks)
                .map(|third| corner(banks, third))
                .collect();
            if let [start, end] = ends[..] {
                ways.entry(start).or_default().push((end, banks));
                ways.entry(end).or_default().push((start, banks));
            }
        }
    }
    let mouths = ways
        .keys()
        .filter(|corner| corner.iter().any(|&at| is_sea(at)));
    let mut reached: BTreeSet<_> = mouths.copied().collect();
    let mut rising: BinaryHeap<_> = reached
        .iter()
        .map(|&mouth| Reverse((i64::MIN, mouth)))
        .collect();
    let mut reaches = Vec::new();
    while let Some(Reverse((level, toward))) = rising.pop() {
        for &(from, banks) in &ways[&toward] {
            if reached.insert(from) {
                let height = from.iter().map(|&at| rise(at)).sum::<i64>();
                rising.push(Reverse((height.max(level), from)));
                reaches.push(Reach {
                    from,
                    toward,
                    banks,
                });
            }
        }
    }
    reaches
}

fn rainfall(relief: &Relief, weather: &Weather, at: Hex) -> i64 {
    let falls = match weather.climate[at] {
        Climate::Tropical => 5,
        Climate::Temperate => 4,
        Climate::Cold => 3,
        Climate::Steppe => 2,
        Climate::Desert => 0,
    };
    let caught = match relief.terrain[at] {
        Terrain::Mountain => 6,
        Terrain::Hill => 2,
        _ => 0,
    };
    falls + caught
}

pub(crate) fn run(
    size: MapSize,
    relief: &Relief,
    weather: &Weather,
    streams: Streams,
) -> Vec<Bank> {
    let reaches = drainage(size, relief, streams);
    let mut flow: BTreeMap<Corner, i64> = BTreeMap::new();
    for reach in reaches.iter().rev() {
        let rain = reach.from.map(|at| rainfall(relief, weather, at));
        let here = flow.entry(reach.from).or_default();
        *here += rain.iter().sum::<i64>();
        let here = *here;
        *flow.entry(reach.toward).or_default() += here;
    }
    let mut mouth_of: BTreeMap<Corner, Corner> = BTreeMap::new();
    let mut systems: BTreeMap<Corner, Vec<Bank>> = BTreeMap::new();
    for reach in reaches
        .iter()
        .filter(|reach| flow[&reach.from] >= RIVER_FLOW)
    {
        let mouth = mouth_of.get(&reach.toward).copied().unwrap_or(reach.toward);
        mouth_of.insert(reach.from, mouth);
        systems.entry(mouth).or_default().push(reach.banks);
    }
    let mut rivers: Vec<_> = systems
        .into_values()
        .filter(|system| system.len() >= SHORTEST)
        .flatten()
        .collect();
    rivers.sort_unstable();
    rivers
}
