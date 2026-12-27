use sim::{Climate, Hex, MapSize, Terrain};

use crate::grid::{Grid, everywhere, highest};
use crate::noise::{PEAK, Streams};
use crate::relief::{Relief, percent};

const DESERT_PERCENT: usize = 11;
const STEPPE_PERCENT: usize = 17;
const COLD_FROM: i64 = 790;
const TROPICS_UNTIL: i64 = 300;
const DRY_BELT: std::ops::Range<i64> = 130..640;
const WARMTH_WIDTH: i64 = 11;
const RAIN_WIDTH: i64 = 13;

pub(crate) struct Weather {
    pub(crate) climate: Grid<Climate>,
    pub(crate) rain: Grid<i64>,
}

fn latitude(size: MapSize, at: Hex) -> i64 {
    let last = i64::from(size.rows.get()) - 1;
    (2 * i64::from(at.row) - last).abs() * PEAK / last.max(1)
}

pub(crate) fn form(size: MapSize, relief: &Relief, streams: Streams) -> Weather {
    let warmth = streams.noise("warmth");
    let clouds = streams.noise("rain");
    let latitude = Grid::new(size, |at| {
        latitude(size, at) + (warmth.at(at, WARMTH_WIDTH, 2) - PEAK / 2) / 3
    });
    let rain = Grid::new(size, |at| clouds.at(at, RAIN_WIDTH, 3));
    let land: Vec<_> = everywhere(size)
        .filter(|&at| relief.terrain[at] != Terrain::Coast)
        .collect();
    let mut climate = Grid::new(size, |at| match latitude[at] {
        _ if relief.terrain[at] == Terrain::Coast => Climate::Temperate,
        COLD_FROM.. => Climate::Cold,
        ..TROPICS_UNTIL => Climate::Tropical,
        _ => Climate::Temperate,
    });
    let desert = percent(land.len(), DESERT_PERCENT);
    let dry = desert + percent(land.len(), STEPPE_PERCENT);
    let belt = land
        .iter()
        .copied()
        .filter(|&at| DRY_BELT.contains(&latitude[at]));
    for (place, at) in highest(belt, dry, |at| -rain[at]).into_iter().enumerate() {
        climate[at] = if place < desert {
            Climate::Desert
        } else {
            Climate::Steppe
        };
    }
    Weather { climate, rain }
}
