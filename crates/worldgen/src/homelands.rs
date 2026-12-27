use std::collections::{BTreeMap, BTreeSet};

use sim::{CITY_SPACING, Hex, MapSize, TileDefinition, WORK_RADIUS};

use crate::grid::{Grid, everywhere, regions};
use crate::noise::Streams;
use crate::{Homeland, Plan, Rule};

pub(crate) const SITES: usize = 3;
pub(crate) const WALK_TO_SITE: usize = 8;
pub(crate) const START_SPACING: u32 = 11;
const WIDEST_SPACING: u32 = 22;
const NEAR: u16 = 2;
const START_NEEDS: Living = Living {
    food: 18,
    production: 6,
};
const SITE_NEEDS: Living = Living {
    food: 12,
    production: 3,
};
const BEST_HEXES: usize = 12;
const GOOD_LAND_PERCENT: usize = 70;
const CITY_STATE_ROOM: u32 = 7;

#[derive(Clone, Copy)]
struct Living {
    food: u32,
    production: u32,
}

impl Living {
    fn covers(self, needs: Living) -> bool {
        self.food >= needs.food && self.production >= needs.production
    }
}

struct Land<'a> {
    size: MapSize,
    tiles: &'a Grid<TileDefinition>,
    living: Grid<Living>,
}

pub(crate) struct Placed {
    pub(crate) empires: Vec<Homeland>,
    pub(crate) city_states: Vec<Hex>,
}

impl Land<'_> {
    fn is_open(&self, at: Hex) -> bool {
        self.tiles[at].terrain.land_cost().is_some()
    }

    fn feeds(&self, at: Hex, needs: Living) -> bool {
        self.is_open(at) && self.living[at].covers(needs)
    }

    fn worth(&self, at: Hex) -> u32 {
        let around = self.size.hexes_within(at, WORK_RADIUS);
        let mut worth: Vec<_> = around
            .filter(|&tile| tile != at)
            .map(|tile| {
                let yields = self.tiles[tile].yields;
                3 * (yields.food + yields.production) + yields.gold
            })
            .collect();
        worth.sort_unstable_by(|one, other| other.cmp(one));
        worth.truncate(BEST_HEXES);
        worth.iter().sum()
    }

    fn walk(&self, from: Hex, steps: usize) -> Vec<Hex> {
        let mut reached = BTreeSet::from([from]);
        let mut walk = Vec::new();
        let mut frontier = vec![from];
        for _ in 0..steps {
            let mut beyond = Vec::new();
            for at in frontier {
                for beside in self.size.neighbors(at) {
                    if self.is_open(beside) && reached.insert(beside) {
                        beyond.push(beside);
                    }
                }
            }
            walk.extend(&beyond);
            frontier = beyond;
        }
        walk
    }

    fn homeland(&self, start: Hex, taken: &[Hex]) -> Option<Homeland> {
        let is_clear =
            |at: Hex, cities: &[Hex]| cities.iter().all(|city| city.distance(at) >= CITY_SPACING);
        if !is_clear(start, taken) {
            return None;
        }
        let mut sites = vec![start];
        for at in self.walk(start, WALK_TO_SITE) {
            if self.feeds(at, SITE_NEEDS) && is_clear(at, &sites) && is_clear(at, taken) {
                sites.push(at);
            }
            if let [_, one, two, three] = sites[..] {
                return Some(Homeland {
                    start,
                    sites: [one, two, three],
                });
            }
        }
        None
    }
}

impl Homeland {
    pub(crate) fn cities(&self) -> impl Iterator<Item = Hex> {
        std::iter::once(self.start).chain(self.sites)
    }
}

fn spread(
    land: &Land,
    candidates: &[Hex],
    region: &Grid<usize>,
    empires: usize,
    spacing: u32,
) -> Result<Vec<Homeland>, Rule> {
    let mut lonely = BTreeSet::new();
    loop {
        let mut chosen: Vec<Homeland> = Vec::new();
        let mut taken = Vec::new();
        let available = candidates
            .iter()
            .filter(|&&at| !lonely.contains(&region[at]));
        for &at in available {
            if chosen.len() == empires {
                break;
            }
            let is_apart = chosen
                .iter()
                .all(|other| other.start.distance(at) >= spacing);
            if let Some(homeland) = is_apart.then(|| land.homeland(at, &taken)).flatten() {
                taken.extend(homeland.cities());
                chosen.push(homeland);
            }
        }
        if chosen.len() < empires {
            return Err(if lonely.is_empty() {
                Rule::Spacing
            } else {
                Rule::Neighbors
            });
        }
        let mut neighbors = BTreeMap::<_, usize>::new();
        for homeland in &chosen {
            *neighbors.entry(region[homeland.start]).or_default() += 1;
        }
        let alone = neighbors
            .iter()
            .find(|&(_, &count)| count == 1 && empires > 1);
        let Some((&solitary, _)) = alone else {
            return Ok(chosen);
        };
        lonely.insert(solitary);
    }
}

fn place_empires(land: &Land, empires: usize) -> Result<Vec<Homeland>, Rule> {
    let mut candidates: Vec<_> = everywhere(land.size)
        .filter(|&at| land.feeds(at, START_NEEDS))
        .collect();
    if candidates.len() < empires {
        return Err(Rule::Living);
    }
    candidates.retain(|&at| land.homeland(at, &[]).is_some());
    if candidates.len() < empires {
        return Err(Rule::Sites);
    }
    let mut worths: Vec<_> = candidates.iter().map(|&at| land.worth(at)).collect();
    worths.sort_unstable();
    let good = worths[worths.len() * GOOD_LAND_PERCENT / 100];
    candidates.sort_by_cached_key(|&at| (land.worth(at).abs_diff(good), at));
    let mut region = Grid::new(land.size, |_| 0);
    for (number, hexes) in regions(land.size, |at| land.is_open(at)).iter().enumerate() {
        for &at in hexes {
            region[at] = number;
        }
    }
    let mut broken = Rule::Spacing;
    for spacing in (START_SPACING..=WIDEST_SPACING).rev() {
        match spread(land, &candidates, &region, empires, spacing) {
            Ok(homelands) => return Ok(homelands),
            Err(rule) => broken = rule,
        }
    }
    Err(broken)
}

fn place_city_states(
    land: &Land,
    empires: &[Homeland],
    city_states: usize,
    streams: Streams,
) -> Result<Vec<Hex>, Rule> {
    let reserved: Vec<_> = empires.iter().flat_map(Homeland::cities).collect();
    let mut open: Vec<_> = everywhere(land.size)
        .filter(|&at| land.feeds(at, SITE_NEEDS))
        .collect();
    streams.dice("city-states").shuffle(&mut open);
    let mut places = Vec::new();
    while places.len() < city_states {
        let room = |at: Hex| {
            let cities = reserved.iter().chain(&places);
            cities
                .map(|city| city.distance(at))
                .min()
                .unwrap_or(u32::MAX)
        };
        open.retain(|&at| room(at) >= CITY_SPACING);
        let best = open.iter().copied();
        let best = best.max_by_key(|&at| room(at).min(CITY_STATE_ROOM));
        places.push(best.ok_or(Rule::CityStates)?);
    }
    Ok(places)
}

pub(crate) fn place(
    plan: Plan,
    tiles: &Grid<TileDefinition>,
    streams: Streams,
) -> Result<Placed, Rule> {
    let size = plan.size;
    let living = Grid::new(size, |at| {
        let around = size.hexes_within(at, NEAR).filter(|&tile| tile != at);
        around.map(|tile| tiles[tile].yields).fold(
            Living {
                food: 0,
                production: 0,
            },
            |sum, yields| Living {
                food: sum.food + yields.food,
                production: sum.production + yields.production,
            },
        )
    });
    let land = Land {
        size,
        tiles,
        living,
    };
    let mut empires = place_empires(&land, plan.empires)?;
    let city_states = place_city_states(&land, &empires, plan.city_states, streams)?;
    streams.dice("seats").shuffle(&mut empires);
    Ok(Placed {
        empires,
        city_states,
    })
}
