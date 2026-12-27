use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use sim::{
    Climate, Content, Feature, Hex, MapSize, Resource, ResourceKind, Terrain, TileDefinition,
};
use worldgen::{CONTINENT_SIZE, GeneratedWorld, landmasses};

const KEY: &str = "  ~ shallows  ^ mountain  n hill  t woodland
  plains: \" temperate  ' tropical  - steppe  : desert  * cold
  features: % marsh  = floodplain  o oasis
  deposits: , bonus  $ luxury  & strategic  @ natural wonder  ! ruins
  1-9 empires, then +  A-Z city-states  | \\ / V rivers";

type Kinds = BTreeMap<Resource, ResourceKind>;

fn find(tile: &TileDefinition, kinds: &Kinds) -> Option<char> {
    if tile.wonder.is_some() {
        return Some('@');
    }
    if tile.ruins {
        return Some('!');
    }
    Some(match kinds[&tile.resource?] {
        ResourceKind::Bonus => ',',
        ResourceKind::Luxury => '$',
        ResourceKind::Strategic => '&',
    })
}

fn symbol(tile: &TileDefinition) -> char {
    match (tile.terrain, tile.feature, tile.climate) {
        (Terrain::Coast, ..) => '~',
        (Terrain::Mountain, ..) => '^',
        (Terrain::Hill, ..) => 'n',
        (Terrain::Woodland, ..) => 't',
        (Terrain::Plain, Some(Feature::Marsh), _) => '%',
        (Terrain::Plain, Some(Feature::Floodplain), _) => '=',
        (Terrain::Plain, Some(Feature::Oasis), _) => 'o',
        (Terrain::Plain, None, Climate::Temperate) => '"',
        (Terrain::Plain, None, Climate::Tropical) => '\'',
        (Terrain::Plain, None, Climate::Steppe) => '-',
        (Terrain::Plain, None, Climate::Desert) => ':',
        (Terrain::Plain, None, Climate::Cold) => '*',
    }
}

fn empire_marks() -> impl Iterator<Item = char> {
    ('1'..='9').chain(std::iter::repeat('+'))
}

fn draw(world: &GeneratedWorld, kinds: &Kinds) -> String {
    let size = MapSize {
        columns: world.map.columns,
        rows: world.map.rows,
    };
    let tiles = &world.map.tiles;
    let mut symbols: BTreeMap<_, _> = tiles.iter().map(|tile| (tile.at, symbol(tile))).collect();
    let is_water = |at| symbols[&at] == '~';
    let is_open_sea = |at: &Hex| is_water(*at) && size.neighbors(*at).all(is_water);
    let open_sea: Vec<_> = symbols.keys().copied().filter(is_open_sea).collect();
    symbols.extend(open_sea.into_iter().map(|at| (at, ' ')));
    let finds = tiles.iter();
    symbols.extend(finds.filter_map(|tile| Some((tile.at, find(tile, kinds)?))));
    symbols.extend(
        world
            .empires
            .iter()
            .map(|home| home.start)
            .zip(empire_marks()),
    );
    symbols.extend(world.city_states.iter().copied().zip('A'..='Z'));
    let rivers: BTreeSet<_> = world.map.rivers.iter().copied().collect();
    let has_river = |one: Hex, other: Option<Hex>| {
        other.is_some_and(|other| rivers.contains(&[one.min(other), one.max(other)]))
    };
    let mut drawing = String::new();
    for row in 0..world.map.rows.get() {
        let shift = row % 2;
        let mut land = " ".repeat(shift.into());
        let mut below = land.clone();
        for column in 0..world.map.columns.get() {
            let at = Hex { column, row };
            let east = Hex {
                column: column + 1,
                row,
            };
            let lower = |column| Hex {
                column,
                row: row + 1,
            };
            let west_bank = has_river(at, (column + shift).checked_sub(1).map(lower));
            let east_bank = has_river(at, Some(lower(column + shift)));
            land.push(symbols[&at]);
            land.push(if has_river(at, Some(east)) { '|' } else { ' ' });
            below.push(match (west_bank, east_bank) {
                (true, true) => 'V',
                (true, false) => '\\',
                (false, true) => '/',
                (false, false) => ' ',
            });
            below.push(' ');
        }
        for line in [land, below] {
            writeln!(drawing, "{}", line.trim_end()).unwrap();
        }
    }
    drawing
}

fn counted<K: Ord + std::fmt::Debug>(kinds: impl Iterator<Item = K>, land: usize) -> String {
    let mut counts = BTreeMap::<K, usize>::new();
    for kind in kinds {
        *counts.entry(kind).or_default() += 1;
    }
    let shares = counts
        .iter()
        .map(|(kind, count)| format!("{kind:?} {}%", count * 100 / land).to_lowercase());
    shares.collect::<Vec<_>>().join(", ")
}

fn places(hexes: impl Iterator<Item = Hex>, names: impl Iterator<Item = char>) -> String {
    let places = names.zip(hexes);
    let places = places.map(|(name, at)| format!("{name} {},{}", at.column, at.row));
    places.collect::<Vec<_>>().join("  ")
}

fn deposits(found: impl Iterator<Item = Resource>) -> String {
    let mut counts = BTreeMap::<_, usize>::new();
    for resource in found {
        *counts.entry(resource.id()).or_default() += 1;
    }
    let counts = counts.iter().map(|(name, count)| format!("{name} {count}"));
    counts.collect::<Vec<_>>().join(", ")
}

pub fn describe(world: &GeneratedWorld, content: &Content) -> String {
    let kinds: Kinds = content
        .occurrences()
        .map(|occurrence| (occurrence.resource, occurrence.kind))
        .collect();
    let of_kind = |kind| {
        let held = world.map.tiles.iter().filter_map(|tile| tile.resource);
        deposits(held.filter(|it| kinds[it] == kind))
    };
    let wonders = world.map.tiles.iter().filter_map(|tile| {
        let at = tile.at;
        let name = tile.wonder?.id();
        Some(format!("{name} {},{}", at.column, at.row))
    });
    let tiles = &world.map.tiles;
    let land: Vec<_> = tiles
        .iter()
        .filter(|tile| tile.terrain != Terrain::Coast)
        .collect();
    let landmasses = landmasses(&world.map);
    let (continents, islands): (Vec<usize>, Vec<usize>) = landmasses
        .into_iter()
        .partition(|&size| size >= CONTINENT_SIZE);
    format!(
        "seed {seed}
attempts {attempts}
land {land} of {hexes} hexes, {share}%
continents {continents:?}, islands {islands:?}
terrain: {terrain}
climates: {climates}
features: {features} hexes, {rivers} river banks
bonus: {bonus}
luxury: {luxury}
strategic: {strategic}
natural wonders: {wonders}
ruins: {ruins}
empires: {empires}
city-states: {city_states}

{KEY}

{drawing}",
        seed = world.seed,
        attempts = world.attempts,
        land = land.len(),
        hexes = tiles.len(),
        share = land.len() * 100 / tiles.len(),
        terrain = counted(land.iter().map(|tile| tile.terrain), land.len()),
        climates = counted(land.iter().map(|tile| tile.climate), land.len()),
        features = land.iter().filter(|tile| tile.feature.is_some()).count(),
        rivers = world.map.rivers.len(),
        bonus = of_kind(ResourceKind::Bonus),
        luxury = of_kind(ResourceKind::Luxury),
        strategic = of_kind(ResourceKind::Strategic),
        wonders = wonders.collect::<Vec<_>>().join("  "),
        ruins = tiles.iter().filter(|tile| tile.ruins).count(),
        empires = places(world.empires.iter().map(|home| home.start), empire_marks()),
        city_states = places(world.city_states.iter().copied(), 'A'..='Z'),
        drawing = draw(world, &kinds),
    )
}
