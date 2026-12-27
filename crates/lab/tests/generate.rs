#[allow(dead_code)]
mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU16;
use std::path::Path;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;

use common::frontier::play_human;
use common::{RULES, assert_rejected, results, run_text};
use rivals::Memory;
use serde_json::{Value, json};
use session::Session;
use sim::{
    ActorId, CITY_SPACING, Climate, Feature, Hex, MapSize, RivalDefinition, Settler, Terrain,
    TileDefinition, UnitDefinition, UnitId, UnitKind, WORK_RADIUS, WorldDefinition, Yields,
};
use worldgen::{
    ATTEMPTS, CONTINENT_SIZE, GeneratedWorld, Homeland, Plan, Rule, generate, landmasses,
};

const SEEDS: u64 = 200;
const HUMAN: ActorId = ActorId(1);
const SETTLING_ROUNDS: u32 = 10;
const SEAT_BIAS_PERCENT: u32 = 2;

struct Atlas<'a> {
    size: MapSize,
    tiles: BTreeMap<Hex, &'a TileDefinition>,
}

impl<'a> Atlas<'a> {
    fn new(world: &'a GeneratedWorld) -> Self {
        let tiles = world.map.tiles.iter().map(|tile| (tile.at, tile));
        Self {
            size: Plan::STANDARD.size,
            tiles: tiles.collect(),
        }
    }

    fn is_open(&self, at: Hex) -> bool {
        self.tiles[&at].terrain.land_cost().is_some()
    }

    fn is_shore(&self, at: Hex) -> bool {
        let mut beside = self.size.neighbors(at);
        beside.any(|next| self.tiles[&next].terrain == Terrain::Coast)
    }

    fn steps_from(&self, start: Hex) -> BTreeMap<Hex, u32> {
        let mut steps = BTreeMap::from([(start, 0)]);
        let mut frontier = vec![start];
        for step in 1.. {
            let reached: BTreeSet<_> = frontier
                .iter()
                .flat_map(|&at| self.size.neighbors(at))
                .filter(|at| self.is_open(*at) && !steps.contains_key(at))
                .collect();
            if reached.is_empty() {
                break;
            }
            steps.extend(reached.iter().map(|&at| (at, step)));
            frontier = reached.into_iter().collect();
        }
        steps
    }

    fn yields_near(&self, center: Hex) -> (u32, u32) {
        let near = self.size.hexes_within(center, 2);
        let near = near.filter(|&at| at != center);
        near.map(|at| self.tiles[&at].yields)
            .fold((0, 0), |(food, production), yields| {
                (food + yields.food, production + yields.production)
            })
    }

    fn best_land(&self, center: Hex) -> u32 {
        let around = self.size.hexes_within(center, WORK_RADIUS);
        let mut worth: Vec<_> = around
            .filter(|&at| at != center)
            .map(|at| {
                let yields = self.tiles[&at].yields;
                3 * (yields.food + yields.production) + yields.gold
            })
            .collect();
        worth.sort_unstable();
        worth.iter().rev().take(12).sum()
    }
}

fn check_starts(world: &GeneratedWorld) {
    let atlas = Atlas::new(world);
    let seed = world.seed;
    assert_eq!(
        (world.empires.len(), world.city_states.len()),
        (8, 16),
        "seed {seed}"
    );
    let cities_of = |home: &Homeland| [&[home.start][..], &home.sites].concat();
    let homes = world.empires.iter().flat_map(cities_of);
    let cities: Vec<_> = homes.chain(world.city_states.iter().copied()).collect();
    assert_eq!(cities.len(), 8 * 4 + 16);
    for (index, &city) in cities.iter().enumerate() {
        assert!(
            atlas.is_open(city),
            "seed {seed}: no city can stand at {city}"
        );
        let earlier = &cities[..index];
        let nearest = earlier.iter().map(|other| other.distance(city)).min();
        assert!(
            nearest.is_none_or(|distance| distance >= CITY_SPACING),
            "seed {seed}: {city} is too close to another city"
        );
    }
    for (index, home) in world.empires.iter().enumerate() {
        let start = home.start;
        let (food, production) = atlas.yields_near(start);
        assert!(
            food >= 18 && production >= 6,
            "seed {seed}: {food} food and {production} production around {start}"
        );
        let steps = atlas.steps_from(start);
        for site in home.sites {
            let (food, production) = atlas.yields_near(site);
            assert!(
                food >= 12 && production >= 3,
                "seed {seed}: poor site {site}"
            );
            assert!(steps[&site] <= 8, "seed {seed}: {site} is a long walk");
        }
        assert!(
            steps.keys().any(|&at| atlas.is_shore(at)),
            "seed {seed}: no way out of {start}"
        );
        let others = world.empires.iter().enumerate();
        let others: Vec<_> = others
            .filter(|&(other, _)| other != index)
            .map(|(_, other)| other.start)
            .collect();
        assert!(
            others.iter().all(|other| other.distance(start) >= 11),
            "seed {seed}: {start} overlaps another start"
        );
        assert!(
            others.iter().any(|other| steps.contains_key(other)),
            "seed {seed}: {start} is alone"
        );
    }
}

fn check_rivers(world: &GeneratedWorld) {
    let atlas = Atlas::new(world);
    let corners = |[one, other]: [Hex; 2]| {
        let shared = atlas.size.neighbors(one);
        shared
            .filter(move |third| third.distance(other) == 1)
            .map(move |third| BTreeSet::from([one, other, third]))
    };
    let mut meeting: BTreeMap<_, Vec<[Hex; 2]>> = BTreeMap::new();
    for &banks in &world.map.rivers {
        for corner in corners(banks) {
            meeting.entry(corner).or_default().push(banks);
        }
    }
    let is_mouth = |corner: &BTreeSet<Hex>| {
        corner
            .iter()
            .any(|at| atlas.tiles[at].terrain == Terrain::Coast)
    };
    let mut frontier: Vec<_> = meeting.keys().filter(|it| is_mouth(it)).cloned().collect();
    let mut flowing = BTreeSet::new();
    while let Some(corner) = frontier.pop() {
        for &banks in &meeting[&corner] {
            if flowing.insert(banks) {
                frontier.extend(corners(banks));
            }
        }
    }
    let rivers: BTreeSet<_> = world.map.rivers.iter().copied().collect();
    assert_eq!(flowing, rivers, "seed {}: a river ends inland", world.seed);
}

fn check_land(world: &GeneratedWorld) {
    let atlas = Atlas::new(world);
    let seed = world.seed;
    let is_water = |at: Hex| atlas.tiles[&at].terrain == Terrain::Coast;
    assert_eq!(atlas.tiles.len(), 80 * 52, "seed {seed}");
    let sizes = landmasses(&world.map);
    let land: usize = sizes.iter().sum();
    let continents = sizes.iter().filter(|&&size| size >= CONTINENT_SIZE);
    assert!((2..=5).contains(&continents.count()), "seed {seed}");
    assert!(sizes[0] * 100 <= land * 65, "seed {seed}: one continent");
    assert!((37..=44).contains(&(land * 100 / atlas.tiles.len())));

    let mut unseen: BTreeSet<_> = atlas.tiles.keys().copied().collect();
    let mut walks = 0;
    let mut seas = 0;
    while let Some(first) = unseen.pop_first() {
        let mut region = vec![first];
        let mut next = 0;
        while let Some(&at) = region.get(next) {
            next += 1;
            let alike = atlas.size.neighbors(at).filter(|&beside| {
                atlas.is_open(beside) == atlas.is_open(first) && is_water(beside) == is_water(first)
            });
            let joined: Vec<_> = alike.filter(|beside| unseen.remove(beside)).collect();
            region.extend(joined);
        }
        walks += usize::from(atlas.is_open(first));
        seas += usize::from(is_water(first));
    }
    assert_eq!(seas, 1, "seed {seed}: a sea is closed in");
    assert!(
        walks <= sizes.len(),
        "seed {seed}: mountains without a pass"
    );

    let banks: BTreeSet<_> = world.map.rivers.iter().flatten().copied().collect();
    for (at, tile) in &atlas.tiles {
        let is_desert = tile.climate == Climate::Desert;
        let by_river = banks.contains(at);
        let is_plain = tile.terrain == Terrain::Plain;
        match tile.feature {
            Some(Feature::Marsh) => assert!(is_plain && by_river && !is_desert, "{at}"),
            Some(Feature::Floodplain) => assert!(is_plain && by_river && is_desert, "{at}"),
            Some(Feature::Oasis) => assert!(is_plain && !by_river && is_desert, "{at}"),
            None => assert!(!(is_plain && by_river && is_desert), "{at}"),
        }
    }
}

struct Survey {
    seed: u64,
    attempts: u32,
    land_percent: usize,
    continents: usize,
    islands: usize,
    rivers: usize,
    apart: u32,
    evenness: u32,
    worth: Vec<u32>,
    climates: usize,
    features: BTreeSet<Feature>,
}

fn survey(world: &GeneratedWorld) -> Survey {
    let tiles = &world.map.tiles;
    let land = tiles.iter().filter(|tile| tile.terrain != Terrain::Coast);
    let landmasses = landmasses(&world.map);
    let continents = landmasses.iter().filter(|&&size| size >= CONTINENT_SIZE);
    let continents = continents.count();
    let atlas = Atlas::new(world);
    let starts: Vec<_> = world.empires.iter().map(|home| home.start).collect();
    let worth: Vec<_> = starts.iter().map(|&at| atlas.best_land(at)).collect();
    let apart = starts.iter().enumerate();
    let apart = apart.flat_map(|(index, at)| starts[..index].iter().map(|it| it.distance(*at)));
    let climates: BTreeSet<Climate> = land.clone().map(|tile| tile.climate).collect();
    Survey {
        seed: world.seed,
        attempts: world.attempts,
        land_percent: land.count() * 100 / tiles.len(),
        continents,
        islands: landmasses.len() - continents,
        rivers: world.map.rivers.len(),
        apart: apart.min().unwrap(),
        evenness: worth.iter().min().unwrap() * 100 / worth.iter().max().unwrap(),
        worth,
        climates: climates.len(),
        features: tiles.iter().filter_map(|tile| tile.feature).collect(),
    }
}

fn report(name: &str, surveys: &[Survey], value: impl Fn(&Survey) -> usize) {
    let mut values: Vec<_> = surveys.iter().map(value).collect();
    values.sort_unstable();
    println!(
        "{name}: least {}, median {}, most {}",
        values[0],
        values[values.len() / 2],
        values[values.len() - 1]
    );
}

#[test]
fn two_hundred_seeds_meet_every_start_rule() {
    let next = AtomicU64::new(1);
    let workers = thread::available_parallelism().map_or(1, |count| count.get());
    let mut surveys: Vec<_> = thread::scope(|scope| {
        let work = || {
            let mut surveys = Vec::new();
            loop {
                let seed = next.fetch_add(1, Ordering::Relaxed);
                if seed > SEEDS {
                    return surveys;
                }
                let world = generate(Plan::STANDARD, seed).unwrap_or_else(|e| panic!("{e}"));
                check_land(&world);
                check_starts(&world);
                check_rivers(&world);
                surveys.push(survey(&world));
            }
        };
        let workers: Vec<_> = (0..workers).map(|_| scope.spawn(work)).collect();
        let done = workers.into_iter().map(|worker| worker.join().unwrap());
        done.flatten().collect()
    });
    surveys.sort_unstable_by_key(|survey| survey.seed);
    assert_eq!(surveys.len(), SEEDS as usize);
    report("land, percent", &surveys, |it| it.land_percent);
    report("continents", &surveys, |it| it.continents);
    report("islands", &surveys, |it| it.islands);
    report("river banks", &surveys, |it| it.rivers);
    report("nearest starts, hexes", &surveys, |it| it.apart as usize);
    report("worst start, percent of best", &surveys, |it| {
        it.evenness as usize
    });
    report("climates", &surveys, |it| it.climates);
    report("features", &surveys, |it| it.features.len());
    report("attempts", &surveys, |it| it.attempts as usize);
    let seats: Vec<u32> = (0..Plan::STANDARD.empires)
        .map(|seat| surveys.iter().map(|it| it.worth[seat]).sum())
        .collect();
    let (poorest, richest) = (seats.iter().min().unwrap(), seats.iter().max().unwrap());
    println!("land by seat over all seeds: {seats:?}");
    assert!(
        (richest - poorest) * 100 <= richest * SEAT_BIAS_PERCENT,
        "a seat is favored: {seats:?}"
    );
    let mut attempts = BTreeMap::<_, u32>::new();
    for survey in &surveys {
        *attempts.entry(survey.attempts).or_default() += 1;
    }
    println!("seeds by attempts: {attempts:?}");
    assert!(surveys.iter().all(|it| it.attempts <= ATTEMPTS));
}

fn print_world(arguments: &[&str]) -> Output {
    let mut lab = Command::new(env!("CARGO_BIN_EXE_lab"));
    lab.arg("generate").args(arguments).output().unwrap()
}

#[test]
fn a_seed_always_prints_the_same_world() {
    let printed = |seed: &str| {
        let output = print_world(&["--seed", seed]);
        assert!(output.status.success());
        String::from_utf8(output.stdout).unwrap()
    };
    let first = printed("5");
    assert_eq!(first, printed("5"));
    assert_ne!(first, printed("6"));
    let world = generate(Plan::STANDARD, 5).unwrap();
    assert_eq!(world, generate(Plan::STANDARD, 5).unwrap());

    let (summary, drawing) = first.split_once("rivers\n\n").unwrap();
    let land = world.map.tiles.iter();
    let land = land.filter(|tile| tile.terrain != Terrain::Coast).count();
    assert!(summary.contains(&format!("land {land} of 4160 hexes")));
    let lines: Vec<_> = drawing.lines().collect();
    assert_eq!(lines.len(), 2 * 52);
    let marked = |at: Hex| {
        let place = 2 * usize::from(at.column) + usize::from(at.row % 2);
        lines[2 * usize::from(at.row)].chars().nth(place)
    };
    for (home, mark) in world.empires.iter().zip('1'..) {
        assert_eq!(marked(home.start), Some(mark));
    }
    for (&at, mark) in world.city_states.iter().zip('A'..) {
        assert_eq!(marked(at), Some(mark));
    }
}

#[test]
fn a_layout_without_a_solution_stops_and_names_the_seed_and_the_rule() {
    let output = print_world(&["--seed", "7", "--empires", "40"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let error = String::from_utf8(output.stderr).unwrap();
    assert_eq!(
        error,
        "seed 7: no world in 20 attempts; the closest one broke the rule: \
         starts that do not overlap\n"
    );

    let standard = Plan::STANDARD;
    let small = MapSize {
        columns: NonZeroU16::new(12).unwrap(),
        rows: NonZeroU16::new(9).unwrap(),
    };
    for (plan, rule) in [
        (
            Plan {
                size: small,
                ..standard
            },
            Rule::Continents,
        ),
        (
            Plan {
                empires: 5_000,
                ..standard
            },
            Rule::Living,
        ),
        (
            Plan {
                city_states: 200,
                ..standard
            },
            Rule::CityStates,
        ),
    ] {
        let failure = generate(plan, 7).unwrap_err();
        assert_eq!(
            (failure.seed, failure.attempts, failure.broken),
            (7, ATTEMPTS, rule)
        );
    }
}

fn campaign(world: &GeneratedWorld) -> WorldDefinition {
    let atlas = Atlas::new(world);
    let starts = world.empires.iter().map(|home| home.start);
    let units = starts.zip(1..).flat_map(|(start, seat)| {
        let mut beside = atlas.size.neighbors(start);
        let scout = beside.find(|&at| atlas.is_open(at)).unwrap();
        [
            (1, UnitKind::Settler, start),
            (2, UnitKind::Warrior, start),
            (3, UnitKind::Scout, scout),
        ]
        .map(|(id, kind, at)| UnitDefinition {
            id: UnitId(id),
            owner: ActorId(seat),
            kind,
            at,
        })
    });
    let mut units = units.collect::<Vec<_>>().into_iter();
    let settler = units.next().unwrap();
    let rivals = (2..=world.empires.len() as u32).map(|seat| RivalDefinition {
        actor: ActorId(seat),
        civilization: None,
        computer: true,
        sources: Vec::new(),
    });
    WorldDefinition {
        seed: world.seed,
        map: world.map.clone(),
        city_center: Yields {
            food: 3,
            production: 2,
            gold: 1,
            science: 2,
            culture: 1,
        },
        buildings: Vec::new(),
        sources: Vec::new(),
        rivals: rivals.collect(),
        settler: Settler {
            id: settler.id,
            at: settler.at,
        },
        actor: HUMAN,
        civilization: None,
        units: units.collect(),
        cities: Vec::new(),
        passage_rights: Vec::new(),
    }
}

#[test]
fn empires_settle_a_generated_world_and_a_save_keeps_its_land() {
    let world = generate(Plan::STANDARD, 11).unwrap();
    let mut game = Session::new(campaign(&world), RULES).unwrap();
    let mut memory = Memory::default();
    while game.world().round() <= SETTLING_ROUNDS {
        play_human(&mut game, &mut memory);
    }
    let position = serde_json::to_value(game.world().position()).unwrap();
    for (seat, actor) in position["actors"].as_array().unwrap().iter().enumerate() {
        let cities = actor["empire"]["cities"].as_array().unwrap();
        assert!(!cities.is_empty(), "empire {} founded nothing", seat + 1);
    }

    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("generated.json");
    game.save(&path).unwrap();
    let loaded = Session::load(&path, RULES).unwrap();
    let seen = loaded.world().observe();
    assert_eq!(seen, game.world().observe());
    let atlas = Atlas::new(&world);
    for (at, tile) in &seen.map.tiles {
        let (tile, made) = (&tile.tile, atlas.tiles[at]);
        assert_eq!((tile.climate, tile.feature), (made.climate, made.feature));
    }
    loaded.replay(RULES).unwrap();
}

#[test]
fn a_scenario_names_climates_and_features() {
    let scenario = |tile: Value| {
        json!({
            "world": {
                "map": {"columns": 3, "rows": 1, "tiles": [tile]},
                "city_center": {"food": 3}, "buildings": [],
                "settler": {"id": 1, "at": {"column": 0, "row": 0}}
            },
            "steps": ["observe"]
        })
    };
    let at = json!({"column": 1, "row": 0});
    let oasis = json!({"at": at, "climate": "desert", "feature": "oasis"});
    let seen = &results("oasis", &scenario(oasis))[0]["outcome"]["observed"];
    let tiles = seen["map"]["tiles"].as_array().unwrap();
    let tile = tiles.iter().find(|tile| tile["tile"]["at"] == at).unwrap();
    assert_eq!(tile["tile"]["climate"], "desert");
    assert_eq!(tile["tile"]["feature"], "oasis");
    let ordinary = tiles.iter().find(|tile| tile["tile"]["at"] != at).unwrap();
    assert!(ordinary["tile"].get("climate").is_none());

    for (name, tile, field) in [
        (
            "hill-oasis",
            json!({"at": at, "terrain": "hill", "feature": "oasis"}),
            "map.tiles[0].feature",
        ),
        (
            "unknown-climate",
            json!({"at": at, "climate": "lunar"}),
            "climate",
        ),
    ] {
        assert_rejected(field, run_text(name, &scenario(tile).to_string()));
    }
}
