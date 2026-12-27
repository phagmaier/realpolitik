use std::collections::BTreeSet;
use std::ops::RangeInclusive;

use sim::{
    CITY_SPACING, Climate, Content, FEWEST_DEPOSITS, Habitat, Hex, Landmark, MapSize,
    NaturalWonder, Occurrence, ResourceKind, Terrain, TileDefinition, WORK_RADIUS,
};

use crate::grid::{Grid, everywhere, regions};
use crate::homelands::Placed;
use crate::noise::{Dice, Streams};
use crate::{Homeland, Rule};

pub const NATURAL_WONDERS: usize = 8;
pub const WONDER_SPACING: u32 = 10;
pub const CLUSTER_RADIUS: u32 = 8;
pub const DEPOSITS_PER_START: RangeInclusive<usize> = 4..=8;
pub const RUINS_FROM_START: u32 = 4;
const LAND_PER_RUINS: usize = 50;
const RUINS_SPACING: u32 = 3;
const WILD_CENTERS_COMPARED: usize = 12;

struct Survey<'a> {
    size: MapSize,
    tiles: &'a mut Grid<TileDefinition>,
    empires: &'a [Homeland],
    cities: Vec<Hex>,
    homeland: Grid<Option<usize>>,
    placed: Grid<bool>,
}

fn nearest(at: Hex, others: &[Hex]) -> u32 {
    let distances = others.iter().map(|other| other.distance(at));
    distances.min().unwrap_or(u32::MAX)
}

impl Survey<'_> {
    fn suits(&self, habitat: Habitat, at: Hex) -> bool {
        habitat.suits(&self.tiles[at]) && !self.placed[at] && !self.cities.contains(&at)
    }

    fn is_homeward(&self, at: Hex) -> bool {
        self.homeland[at].is_some()
    }

    fn on_foot_near(&self, city: Hex) -> impl Iterator<Item = Hex> {
        let near = self.reach(city, WORK_RADIUS.into());
        near.filter(move |&at| self.homeland[at] == self.homeland[city])
    }

    fn has_enough(&self, occurrence: &Occurrence) -> bool {
        let holds = |at: &Hex| self.tiles[*at].resource == Some(occurrence.resource);
        let deposits = everywhere(self.size).filter(holds);
        let on_foot = deposits.filter(|&at| self.is_homeward(at)).count();
        on_foot >= FEWEST_DEPOSITS.into()
    }

    fn reach(&self, center: Hex, radius: u32) -> impl Iterator<Item = Hex> {
        self.size.hexes_within(center, radius as u16)
    }

    fn hexes_for(&self, habitat: Habitat) -> Vec<Hex> {
        let everywhere = everywhere(self.size);
        everywhere.filter(|&at| self.suits(habitat, at)).collect()
    }

    fn lies_beside(&self, climates: &[Climate], at: Hex) -> bool {
        self.size.neighbors(at).any(|beside| {
            let tile = self.tiles[beside];
            tile.terrain != Terrain::Coast && climates.contains(&tile.climate)
        })
    }

    fn holds(&self, landmark: &Landmark, at: Hex) -> bool {
        let habitat = landmark.habitat;
        let tile = self.tiles[at];
        let has_climate = match tile.terrain {
            Terrain::Coast => self.lies_beside(habitat.climates, at),
            _ => habitat.climates.contains(&tile.climate),
        };
        let is_a_site =
            |beside: Hex| self.is_homeward(beside) && nearest(beside, &self.cities) >= CITY_SPACING;
        tile.terrain == habitat.terrain
            && has_climate
            && nearest(at, &self.cities) > WORK_RADIUS.into()
            && self.size.neighbors(at).any(is_a_site)
    }

    fn put_deposit(&mut self, occurrence: &Occurrence, at: Hex) {
        self.tiles[at].resource = Some(occurrence.resource);
        self.placed[at] = true;
    }

    fn put_wonders(&mut self, landmarks: &[Landmark], streams: Streams) -> Result<(), Rule> {
        let mut dice = streams.dice("natural-wonders");
        let mut order: Vec<_> = landmarks.iter().collect();
        dice.shuffle(&mut order);
        let mut standing: Vec<(Hex, NaturalWonder)> = Vec::new();
        for landmark in order {
            if standing.len() == NATURAL_WONDERS {
                break;
            }
            let is_apart = |at: Hex| {
                let mut others = standing.iter();
                others.all(|(other, _)| other.distance(at) >= WONDER_SPACING)
            };
            let everywhere = everywhere(self.size);
            let places = everywhere.filter(|&at| self.holds(landmark, at) && is_apart(at));
            let places: Vec<_> = places.collect();
            if places.is_empty() {
                continue;
            }
            let at = places[dice.roll(places.len())];
            standing.push((at, landmark.wonder));
            self.placed[at] = true;
            self.tiles[at].wonder = Some(landmark.wonder);
            self.tiles[at].yields = landmark.yields;
        }
        if standing.len() == NATURAL_WONDERS.min(landmarks.len()) {
            Ok(())
        } else {
            Err(Rule::Wonders)
        }
    }

    fn cluster(&self, habitat: Habitat, center: Hex) -> Vec<Hex> {
        let around = self.reach(center, CLUSTER_RADIUS);
        around.filter(|&at| self.suits(habitat, at)).collect()
    }

    fn has_room(&self, occurrence: &Occurrence, center: Hex) -> bool {
        self.cluster(occurrence.habitat, center).len() >= occurrence.deposits
    }

    fn places_beside(&self, habitat: Habitat, anchors: &[Hex]) -> Vec<(Hex, Hex)> {
        let places = anchors.iter().flat_map(|&anchor| {
            let near = self.on_foot_near(anchor);
            let near = near.filter(|&at| self.suits(habitat, at));
            near.map(move |at| (anchor, at))
        });
        places.collect()
    }

    fn spread_around(&mut self, occurrence: &Occurrence, center: Hex, dice: &mut Dice) {
        let mut hexes = self.cluster(occurrence.habitat, center);
        dice.shuffle(&mut hexes);
        let mut standing: Vec<_> = self
            .reach(center, CLUSTER_RADIUS)
            .filter(|&at| self.tiles[at].resource == Some(occurrence.resource))
            .collect();
        for spacing in [3, 2, 1] {
            for &at in &hexes {
                if standing.len() < occurrence.deposits
                    && nearest(at, &standing) >= spacing
                    && !self.crowds_a_start(at)
                {
                    standing.push(at);
                    self.put_deposit(occurrence, at);
                }
            }
        }
    }

    fn put_luxuries(&mut self, luxuries: &[Occurrence], streams: Streams) -> Result<(), Rule> {
        let mut dice = streams.dice("luxuries");
        let mut luxuries: Vec<_> = luxuries.iter().collect();
        dice.shuffle(&mut luxuries);
        let own = self.empires.iter().map(|home| vec![home.start]);
        let other = self.empires.iter().map(|home| home.sites.to_vec());
        let needs: Vec<_> = own.chain(other).collect();
        if luxuries.len() < needs.len() {
            return Err(Rule::LuxuryKinds);
        }
        let fits: Vec<Vec<usize>> = needs
            .iter()
            .map(|anchors| {
                let suitable = luxuries.iter().enumerate().filter(|(_, luxury)| {
                    let places = self.places_beside(luxury.habitat, anchors);
                    let mut centers = places.iter().map(|&(anchor, _)| anchor);
                    centers.any(|center| self.has_room(luxury, center))
                });
                suitable.map(|(index, _)| index).collect()
            })
            .collect();
        let assigned = assign(&fits, luxuries.len()).ok_or(Rule::Luxuries)?;
        let mut centers = Vec::new();
        for (anchors, &index) in needs.iter().zip(&assigned) {
            let mut places = self.places_beside(luxuries[index].habitat, anchors);
            places.retain(|&(anchor, _)| self.has_room(luxuries[index], anchor));
            if places.is_empty() {
                return Err(Rule::Luxuries);
            }
            let (anchor, at) = places[dice.roll(places.len())];
            self.put_deposit(luxuries[index], at);
            centers.push((index, anchor));
        }
        let mut homes: Vec<_> = self.empires.iter().map(|home| home.start).collect();
        for index in (0..luxuries.len()).filter(|index| !assigned.contains(index)) {
            let mut places = self.hexes_for(luxuries[index].habitat);
            dice.shuffle(&mut places);
            places.retain(|&at| self.is_homeward(at) && self.has_room(luxuries[index], at));
            places.truncate(WILD_CENTERS_COMPARED);
            let wildest = places.into_iter().max_by_key(|&at| nearest(at, &homes));
            let center = wildest.ok_or(Rule::Resources)?;
            homes.push(center);
            centers.push((index, center));
        }
        for (index, center) in centers {
            self.spread_around(luxuries[index], center, &mut dice);
            if !self.has_enough(luxuries[index]) {
                return Err(Rule::Resources);
            }
        }
        Ok(())
    }

    fn deposits_near(&self, start: Hex) -> usize {
        let near = self.on_foot_near(start);
        near.filter(|&at| self.tiles[at].resource.is_some()).count()
    }

    fn crowds_a_start(&self, at: Hex) -> bool {
        let mut starts = self.empires.iter().map(|home| home.start);
        starts.any(|start| {
            start.distance(at) <= WORK_RADIUS.into()
                && self.deposits_near(start) >= *DEPOSITS_PER_START.end()
        })
    }

    fn put_common(&mut self, common: &[Occurrence], streams: Streams) -> Result<(), Rule> {
        let mut dice = streams.dice("deposits");
        let mut left: Vec<_> = common.iter().map(|it| it.deposits).collect();
        for start in self.empires.iter().map(|home| home.start) {
            while self.deposits_near(start) < *DEPOSITS_PER_START.start() {
                let mut places = Vec::new();
                for (index, occurrence) in common.iter().enumerate() {
                    if left[index] > 0 {
                        let near = self.on_foot_near(start);
                        let near = near.filter(|&at| self.suits(occurrence.habitat, at));
                        places.extend(near.map(|at| (index, at)));
                    }
                }
                if places.is_empty() {
                    return Err(Rule::Resources);
                }
                let (index, at) = places[dice.roll(places.len())];
                left[index] -= 1;
                self.put_deposit(&common[index], at);
            }
        }
        let mut order: Vec<_> = (0..common.len()).collect();
        dice.shuffle(&mut order);
        for index in order {
            let occurrence = &common[index];
            let mut hexes = self.hexes_for(occurrence.habitat);
            dice.shuffle(&mut hexes);
            let mut standing: Vec<_> = everywhere(self.size)
                .filter(|&at| self.tiles[at].resource == Some(occurrence.resource))
                .collect();
            for _ in 0..left[index] {
                hexes.retain(|&at| !self.crowds_a_start(at));
                let farthest = hexes.iter().copied();
                let farthest = farthest.max_by_key(|&at| nearest(at, &standing));
                let Some(at) = farthest.filter(|&at| nearest(at, &standing) > 1) else {
                    break;
                };
                standing.push(at);
                self.put_deposit(occurrence, at);
            }
            if !self.has_enough(occurrence) {
                return Err(Rule::Resources);
            }
        }
        Ok(())
    }

    fn put_ruins(&mut self, streams: Streams) {
        let land = everywhere(self.size).filter(|&at| self.tiles[at].terrain != Terrain::Coast);
        let wanted = land.count() / LAND_PER_RUINS;
        let starts: Vec<_> = self.empires.iter().map(|home| home.start).collect();
        let everywhere = everywhere(self.size);
        let mut hexes: Vec<_> = everywhere
            .filter(|&at| {
                self.is_homeward(at)
                    && !self.placed[at]
                    && !self.cities.contains(&at)
                    && nearest(at, &starts) >= RUINS_FROM_START
            })
            .collect();
        streams.dice("ruins").shuffle(&mut hexes);
        let mut standing = Vec::new();
        for at in hexes {
            if standing.len() < wanted && nearest(at, &standing) >= RUINS_SPACING {
                standing.push(at);
                self.placed[at] = true;
                self.tiles[at].ruins = true;
            }
        }
    }
}

fn assign(fits: &[Vec<usize>], count: usize) -> Option<Vec<usize>> {
    fn settle(
        need: usize,
        fits: &[Vec<usize>],
        tried: &mut BTreeSet<usize>,
        holder: &mut [Option<usize>],
    ) -> bool {
        for &candidate in &fits[need] {
            if !tried.insert(candidate) {
                continue;
            }
            let is_free = holder[candidate].is_none_or(|other| settle(other, fits, tried, holder));
            if is_free {
                holder[candidate] = Some(need);
                return true;
            }
        }
        false
    }

    let mut holder = vec![None; count];
    for need in 0..fits.len() {
        if !settle(need, fits, &mut BTreeSet::new(), &mut holder) {
            return None;
        }
    }
    let of = |need| holder.iter().position(|&held| held == Some(need));
    (0..fits.len()).map(of).collect()
}

pub(crate) fn place(
    size: MapSize,
    tiles: &mut Grid<TileDefinition>,
    homes: &Placed,
    content: &Content,
    streams: Streams,
) -> Result<(), Rule> {
    let mut homeland = Grid::new(size, |_| None);
    let is_open = |at: Hex| tiles[at].terrain.land_cost().is_some();
    for (number, region) in regions(size, is_open).into_iter().enumerate() {
        if homes
            .empires
            .iter()
            .any(|home| region.contains(&home.start))
        {
            for at in region {
                homeland[at] = Some(number);
            }
        }
    }
    let homelands = homes.empires.iter().flat_map(Homeland::cities);
    let mut survey = Survey {
        size,
        tiles,
        empires: &homes.empires,
        cities: homelands.chain(homes.city_states.iter().copied()).collect(),
        homeland,
        placed: Grid::new(size, |_| false),
    };
    let landmarks: Vec<_> = content.landmarks().collect();
    let (luxuries, common): (Vec<_>, Vec<_>) = content
        .occurrences()
        .partition(|occurrence| occurrence.kind == ResourceKind::Luxury);
    survey.put_wonders(&landmarks, streams)?;
    survey.put_luxuries(&luxuries, streams)?;
    survey.put_common(&common, streams)?;
    if content.has_ruins() {
        survey.put_ruins(streams);
    }
    Ok(())
}
