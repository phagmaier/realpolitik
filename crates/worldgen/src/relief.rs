use std::collections::BTreeSet;

use sim::{Hex, MapSize, Terrain};

use crate::grid::{Grid, everywhere, from_edge, highest, regions};
use crate::noise::{HEX_WIDTH, Noise, PEAK, Streams, straight_distance};

const LAND_PERCENT: usize = 38;
const LAND_VARIATION: usize = 6;
const FEWEST_CORES: usize = 2;
const CORE_CHOICES: usize = 3;
const CORE_LAYOUTS: usize = 40;
const CORE_MARGIN: u16 = 9;
const SHORE_WIDTH: i64 = 16;
const COVE_WIDTH: i64 = 5;
const FALL_PER_HEX: i64 = 15;
const CHANNEL_WIDTH: i64 = 9;
const CHANNEL_DEPTH: i64 = 40;
const OPEN_EDGE: u16 = 2;
const SLOPING_EDGE: u16 = 7;
const EDGE_FALL: i64 = 55;

const MOUNTAIN_PERCENT: usize = 9;
const HILL_PERCENT: usize = 23;
const RANGE_WIDTH: i64 = 15;
const HILL_WIDTH: i64 = 5;
const CRAG_WIDTH: i64 = 4;
const RANGE_BREAKS: i64 = 3;
const FOOTHILLS: i64 = 5;

pub(crate) struct Relief {
    pub(crate) terrain: Grid<Terrain>,
    pub(crate) height: Grid<i64>,
}

pub(crate) fn percent(of: usize, percent: usize) -> usize {
    of * percent / 100
}

fn cores(size: MapSize, streams: Streams) -> Vec<Hex> {
    let mut dice = streams.dice("continents");
    let count = FEWEST_CORES + dice.roll(CORE_CHOICES);
    let inner: Vec<_> = everywhere(size)
        .filter(|&at| from_edge(size, at) >= CORE_MARGIN)
        .collect();
    if inner.is_empty() {
        return vec![Hex {
            column: size.columns.get() / 2,
            row: size.rows.get() / 2,
        }];
    }
    (0..CORE_LAYOUTS)
        .map(|_| {
            (0..count)
                .map(|_| inner[dice.roll(inner.len())])
                .collect::<Vec<_>>()
        })
        .max_by_key(|layout| {
            let pairs = layout.iter().enumerate();
            pairs
                .flat_map(|(index, at)| layout[..index].iter().map(|other| other.distance(*at)))
                .min()
        })
        .expect("at least one layout")
}

fn heights(size: MapSize, streams: Streams) -> Grid<i64> {
    let cores = cores(size, streams);
    let shore = streams.noise("shore");
    let coves = streams.noise("coves");
    Grid::new(size, |at| {
        let mut distances: Vec<_> = cores
            .iter()
            .map(|&core| straight_distance(core, at))
            .collect();
        distances.sort_unstable();
        let nearest = distances[0];
        let channel = CHANNEL_WIDTH * HEX_WIDTH;
        let clear = distances
            .get(1)
            .map_or(channel, |next| (next - nearest).min(channel));
        let edge = SLOPING_EDGE.saturating_sub(from_edge(size, at));
        shore.at(at, SHORE_WIDTH, 3) + coves.at(at, COVE_WIDTH, 2) / 3
            - nearest * FALL_PER_HEX / HEX_WIDTH
            - (channel - clear) * CHANNEL_DEPTH / HEX_WIDTH
            - i64::from(edge) * EDGE_FALL
    })
}

fn raise_land(size: MapSize, height: &Grid<i64>, streams: Streams) -> BTreeSet<Hex> {
    let hexes = usize::from(size.columns.get()) * usize::from(size.rows.get());
    let share = LAND_PERCENT + streams.dice("land").roll(LAND_VARIATION);
    let inside = everywhere(size).filter(|&at| from_edge(size, at) >= OPEN_EDGE);
    let mut land: BTreeSet<_> = highest(inside, percent(hexes, share), |at| height[at])
        .into_iter()
        .collect();
    let lakes: Vec<_> = regions(size, |at| !land.contains(&at))
        .into_iter()
        .filter(|water| water.iter().all(|&at| from_edge(size, at) > 0))
        .flatten()
        .collect();
    land.extend(lakes);
    land
}

fn nearest_beyond(size: MapSize, terrain: &Grid<Terrain>, from: &[Hex]) -> Option<Vec<Hex>> {
    let mut previous: Grid<Option<Hex>> = Grid::new(size, |_| None);
    let mut reached: BTreeSet<_> = from.iter().copied().collect();
    let mut queue = from.to_vec();
    let mut next = 0;
    while let Some(&at) = queue.get(next) {
        next += 1;
        for beside in size.neighbors(at) {
            if terrain[beside] == Terrain::Coast || !reached.insert(beside) {
                continue;
            }
            previous[beside] = Some(at);
            if terrain[beside] != Terrain::Mountain {
                let back = std::iter::successors(previous[beside], |&at| previous[at]);
                return Some(
                    back.filter(|&at| terrain[at] == Terrain::Mountain)
                        .collect(),
                );
            }
            queue.push(beside);
        }
    }
    None
}

fn thinnest_barrier(size: MapSize, terrain: &Grid<Terrain>, landmass: &[Hex]) -> Option<Vec<Hex>> {
    let walkable = regions(size, |at| terrain[at].land_cost().is_some());
    let widest = walkable
        .into_iter()
        .filter(|region| landmass.contains(&region[0]))
        .max_by_key(Vec::len)?;
    nearest_beyond(size, terrain, &widest)
}

fn open_passes(size: MapSize, terrain: &mut Grid<Terrain>) {
    for landmass in regions(size, |at| terrain[at] != Terrain::Coast) {
        while let Some(barrier) = thinnest_barrier(size, terrain, &landmass) {
            for at in barrier {
                terrain[at] = Terrain::Hill;
            }
        }
    }
}

fn from_contour(size: MapSize, noise: &Noise, at: Hex) -> i64 {
    let here = noise.at(at, RANGE_WIDTH, 2);
    let beside = size
        .neighbors(at)
        .map(|next| noise.at(next, RANGE_WIDTH, 2));
    let steepness = beside.map(|next| (next - here).abs()).max().unwrap_or(0);
    (here - PEAK / 2).abs() * PEAK / steepness.max(1)
}

pub(crate) fn raise(size: MapSize, streams: Streams) -> Relief {
    let height = heights(size, streams);
    let land = raise_land(size, &height, streams);
    let ranges = streams.noise("ranges");
    let from_range = Grid::new(size, |at| from_contour(size, &ranges, at));
    let crags = streams.noise("crags");
    let mountains: BTreeSet<_> = highest(
        land.iter().copied(),
        percent(land.len(), MOUNTAIN_PERCENT),
        |at| RANGE_BREAKS * crags.at(at, CRAG_WIDTH, 2) - from_range[at],
    )
    .into_iter()
    .collect();
    let slopes = streams.noise("slopes");
    let hills = highest(
        land.difference(&mountains).copied(),
        percent(land.len(), HILL_PERCENT),
        |at| FOOTHILLS * slopes.at(at, HILL_WIDTH, 2) - from_range[at].min(3 * PEAK),
    );
    let mut terrain = Grid::new(size, |at| {
        if mountains.contains(&at) {
            Terrain::Mountain
        } else if land.contains(&at) {
            Terrain::Plain
        } else {
            Terrain::Coast
        }
    });
    for at in hills {
        terrain[at] = Terrain::Hill;
    }
    open_passes(size, &mut terrain);
    Relief { terrain, height }
}
