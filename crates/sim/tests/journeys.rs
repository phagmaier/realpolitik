use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use sim::{
    ActorId, Climate, Hex, MapSize, MapView, MovePreview, Moves, RoadCondition, SeenTile, Terrain,
    TileDefinition, Unit, UnitDefinition, UnitId, UnitKind, Yields, fingerprint,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Arrival {
    turns: u32,
    spent: Moves,
    uncertain: bool,
}

type Paths = BTreeMap<Hex, (Arrival, Hex)>;

fn neighbors(size: MapSize, from: Hex) -> impl Iterator<Item = Hex> {
    size.hexes_within(from, 1).filter(move |&at| at != from)
}

fn search(map: &MapView, unit: Unit, last_turn: u32, closed: &BTreeSet<Hex>) -> Paths {
    let foreign = map.contacts.iter().map(|other| other.at);
    let foreign: BTreeSet<_> = foreign.chain(closed.iter().copied()).collect();
    let crowded: BTreeSet<_> = map
        .units
        .iter()
        .filter(|other| other.id != unit.id && other.kind.same_slot(unit.kind))
        .map(|other| other.at)
        .collect();
    let start = Arrival {
        turns: 0,
        spent: Moves::ZERO,
        uncertain: false,
    };
    let mut arrivals = BTreeMap::from([(unit.at, (start, unit.at))]);
    let mut pending = BinaryHeap::from([Reverse((start, unit.at))]);
    while let Some(Reverse((now, from))) = pending.pop() {
        if arrivals[&from].0 != now {
            continue;
        }
        for to in neighbors(map.size, from) {
            let terrain = map.tiles.get(&to).map(|seen| seen.tile.terrain);
            let Some(entry) = terrain.unwrap_or_default().land_cost() else {
                continue;
            };
            let edge = [from.min(to), from.max(to)];
            let has_road = |at: &Hex| {
                let seen = map.tiles.get(at);
                seen.is_some_and(|seen| seen.tile.road == Some(RoadCondition::Complete))
            };
            let cost = match (map.rivers.contains(&edge), has_road(&from) && has_road(&to)) {
                (true, _) => Moves::whole(entry + 1),
                (false, true) => Moves::HALF,
                (false, false) => Moves::whole(entry),
            };
            let first_turn = now.turns == 0;
            let allowance = if first_turn {
                unit.movement
            } else {
                unit.kind.allowance()
            };
            let spent = now.spent + cost;
            let continues = spent <= allowance && !(first_turn && crowded.contains(&to));
            let next = Arrival {
                turns: now.turns + u32::from(!continues),
                spent: if continues { spent } else { cost },
                uncertain: now.uncertain || !map.visible.contains(&to),
            };
            if next.turns > last_turn
                || foreign.contains(&to)
                || arrivals.get(&to).is_some_and(|&(known, _)| known <= next)
            {
                continue;
            }
            arrivals.insert(to, (next, from));
            pending.push(Reverse((next, to)));
        }
    }
    arrivals
}

fn empty_map(size: MapSize, unit: Unit) -> MapView {
    MapView {
        actor: ActorId(1),
        size,
        units: vec![unit],
        contacts: Vec::new(),
        borders: Vec::new(),
        blocked_sites: BTreeSet::new(),
        visible: BTreeSet::new(),
        tiles: BTreeMap::new(),
        rivers: BTreeSet::new(),
    }
}

fn random_map(seed: u64) -> (MapView, BTreeSet<Hex>) {
    let roll = |key: u8, sides: u64| (fingerprint(&(seed, key)) >> 20) % sides;
    let size = MapSize {
        columns: (1 + roll(0, 23) as u16).try_into().unwrap(),
        rows: (1 + roll(1, 18) as u16).try_into().unwrap(),
    };
    let start = Hex {
        column: roll(2, size.columns.get().into()) as u16,
        row: roll(3, size.rows.get().into()) as u16,
    };
    let kinds = [
        UnitKind::Warrior,
        UnitKind::Settler,
        UnitKind::Worker,
        UnitKind::Scout,
    ];
    let kind = kinds[seed as usize % kinds.len()];
    let steps = if kind == UnitKind::Scout { 4 } else { 3 };
    let unit = Unit {
        id: UnitId(1),
        at: start,
        kind,
        movement: (0..roll(4, 1 + 2 * steps)).fold(Moves::ZERO, |sum, _| sum + Moves::HALF),
        supplied_by: None,
    };
    let mut map = empty_map(size, unit);
    let mut closed = BTreeSet::new();
    for at in size.hexes_within(start, u16::MAX) {
        let dice = fingerprint(&(seed, at)) >> 16;
        let terrain = match dice % 10 {
            0 if at != start => Terrain::Mountain,
            1 if at != start => Terrain::Coast,
            2 | 3 => Terrain::Woodland,
            4 | 5 => Terrain::Hill,
            _ => Terrain::Plain,
        };
        let visible = start.distance(at) <= 1 || dice >> 8 & 1 == 0;
        if visible {
            map.visible.insert(at);
        } else if dice >> 9 & 1 == 0 {
            continue;
        }
        map.tiles.insert(
            at,
            SeenTile {
                tile: TileDefinition {
                    at,
                    terrain,
                    climate: Climate::default(),
                    feature: None,
                    yields: Yields::default(),
                    improvement: None,
                    resource: None,
                    road: match (dice >> 24) % 5 {
                        0 | 1 => Some(RoadCondition::Complete),
                        2 => Some(RoadCondition::Damaged),
                        _ => None,
                    },
                },
                last_seen: if visible { 2 } else { 1 },
                foreign_owner: None,
                foreign_city: None,
            },
        );
        for other in neighbors(size, at).filter(|other| map.tiles.contains_key(other)) {
            if (fingerprint(&(seed, other, at)) >> 20).is_multiple_of(5) {
                map.rivers.insert([other, at]);
            }
        }
        if at == start || terrain.land_cost().is_none() {
            continue;
        }
        let kind = kinds[(dice >> 16) as usize % kinds.len()];
        match (dice >> 12) % 10 {
            0 if visible => map.units.push(Unit {
                id: UnitId(map.units.len() as u32 + 1),
                kind,
                at,
                movement: kind.allowance(),
                supplied_by: None,
            }),
            1 if visible => map.contacts.push(UnitDefinition {
                id: UnitId(map.contacts.len() as u32 + 1),
                owner: ActorId(2),
                kind,
                at,
            }),
            2 if !visible => {
                closed.insert(at);
            }
            _ => {}
        }
    }
    (map, closed)
}

#[test]
fn a_small_island_on_a_large_map_does_not_wrap_across_columns() {
    let size = MapSize {
        columns: u16::MAX.try_into().unwrap(),
        rows: u16::MAX.try_into().unwrap(),
    };
    let start = Hex {
        column: u16::MAX - 2,
        row: 0,
    };
    let unit = Unit {
        id: UnitId(1),
        kind: UnitKind::Warrior,
        at: start,
        movement: Moves::whole(3),
        supplied_by: None,
    };
    let map = empty_map(size, unit);
    let east = Hex {
        column: u16::MAX - 1,
        row: 0,
    };
    let closed = [start, east]
        .into_iter()
        .flat_map(|at| neighbors(map.size, at))
        .filter(|&at| at != start && at != east)
        .collect();
    let paths = map.journeys_avoiding(unit, &closed);
    assert_eq!(
        paths.destinations().collect::<Vec<_>>(),
        [(start, 0), (east, 0)]
    );
    assert_eq!(paths.route(east), [east]);
    let outside = Hex {
        column: start.column,
        row: u16::MAX,
    };
    assert_eq!(paths.turns(outside), None);
    assert!(paths.route(outside).is_empty());
}

#[test]
fn every_hex_matches_the_ordered_search_on_200_maps() {
    for seed in 0..200 {
        let (map, closed) = random_map(seed);
        let unit = map.units[0];
        let open = BTreeSet::new();
        let reachable: Vec<_> = search(&map, unit, 0, &open)
            .into_iter()
            .filter(|&(at, _)| at != unit.at)
            .map(|(at, (arrival, _))| MovePreview {
                at,
                cost: arrival.spent,
                uncertain: arrival.uncertain,
            })
            .collect();
        assert_eq!(map.reachable(unit.id).unwrap(), reachable, "seed {seed}");
        for at in map.size.hexes_within(unit.at, u16::MAX) {
            assert!(
                map.size.neighbors(at).eq(neighbors(map.size, at)),
                "seed {seed}, neighbors of {at}"
            );
        }
        for avoided in [&open, &closed] {
            let expected = search(&map, unit, u32::MAX, avoided);
            let actual = map.journeys_avoiding(unit, avoided);
            let destinations = expected.iter().map(|(&at, (now, _))| (at, now.turns));
            assert!(actual.destinations().eq(destinations), "seed {seed}");
            for to in map.size.hexes_within(unit.at, u16::MAX) {
                let arrival = expected.get(&to).map(|entry| entry.0);
                let mut route = Vec::new();
                let mut at = to;
                while at != unit.at && arrival.is_some() {
                    route.push(at);
                    at = expected[&at].1;
                }
                route.reverse();
                assert_eq!(
                    (
                        actual.turns(to),
                        actual.spent_on_arrival(to),
                        actual.is_uncertain(to)
                    ),
                    (
                        arrival.map(|a| a.turns),
                        arrival.map(|a| a.spent),
                        arrival.is_some_and(|a| a.uncertain)
                    ),
                    "seed {seed}, {to}"
                );
                assert_eq!(actual.route(to), route, "seed {seed}, {to}");
                route.retain(|at| expected[at].0.turns == 0);
                assert_eq!(actual.steps_this_turn(to), route, "seed {seed}, {to}");
            }
        }
    }
}
