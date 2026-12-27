#[allow(dead_code)]
mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use common::{RULES, assert_rejected, run_text};
use serde_json::{Value, json};
use session::Session;
use sim::{ActorId, Content, Hex, Order, Position, UnitId, World, WorldDefinition};

const SHIPPED_RULES: &str = include_str!("../../../content/rules.json");
const HUMAN: ActorId = ActorId(1);
const RIVAL: ActorId = ActorId(2);
const APART: u16 = 4;

fn at(column: u16) -> Hex {
    Hex { column, row: 0 }
}

fn row(seed: u64, settlers: &[u32]) -> Value {
    let columns = settlers.iter().sum::<u32>() * u32::from(APART);
    let owners = settlers.iter().zip(1..);
    let owned = owners.flat_map(|(&count, owner)| (1..=count).map(move |id| (owner, id)));
    let mut places = (0..).step_by(usize::from(APART)).map(at);
    let units: Vec<_> = owned
        .zip(&mut places)
        .map(|((owner, id), at)| json!({"owner":owner,"id":id,"kind":"settler","at":at}))
        .collect();
    let rivals: Vec<_> = (2..=settlers.len()).map(|n| json!({"actor":n})).collect();
    json!({
        "seed": seed, "map": {"columns": columns, "rows": 1, "tiles": []},
        "city_center": {}, "buildings": [], "rivals": rivals,
        "settler": {"id": units[0]["id"], "at": units[0]["at"]}, "units": units[1..]
    })
}

fn definition(world: Value) -> WorldDefinition {
    serde_json::from_value(world).unwrap()
}

fn listed(civilization: &str) -> Vec<String> {
    let rules: Value = serde_json::from_str(RULES).unwrap();
    let list = &rules["entries"][civilization]["source"]["civilization"]["cities"];
    serde_json::from_value(list.clone()).unwrap()
}

fn found(game: &mut Session, settlers: impl IntoIterator<Item = u32>) {
    for settler in settlers {
        let settler = UnitId(settler);
        let actor = game.world().map().actor;
        game.play(actor, &Order::FoundCity { settler }).unwrap();
    }
}

fn own_names(game: &Session) -> Vec<String> {
    let cities = game.world().observe().cities;
    cities.into_iter().map(|city| city.name).collect()
}

fn everyone_founds(world: Value, settlers: &[u32]) -> (Session, Vec<Vec<String>>) {
    let mut game = Session::new(definition(world), RULES).unwrap();
    let mut names = Vec::new();
    for &count in settlers {
        found(&mut game, 1..=count);
        names.push(own_names(&game));
        let actor = game.world().map().actor;
        game.play(actor, &Order::EndTurn).unwrap();
    }
    (game, names)
}

fn distinct(names: &[Vec<String>]) -> usize {
    names.iter().flatten().collect::<BTreeSet<_>>().len()
}

#[test]
fn every_list_is_long_enough_and_says_where_it_comes_from() {
    let rules: Value = serde_json::from_str(SHIPPED_RULES).unwrap();
    let entries = rules["entries"].as_object().unwrap();
    let of_kind = |kind| {
        let sources = entries.values().map(|entry| &entry["source"]);
        sources
            .filter_map(|source| source.get(kind))
            .collect::<Vec<_>>()
    };
    let city_states = of_kind("city_state");
    assert_eq!(city_states.len(), 16);
    for city_state in city_states {
        assert!(!city_state["sources"].as_array().unwrap().is_empty());
    }
    let civilizations = of_kind("civilization");
    assert_eq!(civilizations.len(), 8);
    for civilization in civilizations {
        assert!(civilization["cities"].as_array().unwrap().len() >= 20);
        assert!(!civilization["sources"].as_array().unwrap().is_empty());
    }
}

#[test]
fn names_never_repeat_even_when_both_lists_run_out_twice() {
    let settlers = [65, 65];
    let (game, names) = everyone_founds(row(7, &settlers), &settlers);
    assert_eq!(distinct(&names), 130);
    for (names, civilization) in names.iter().zip(["egypt", "phoenicia"]) {
        let list = listed(civilization);
        assert_eq!(names[0], list[0]);
        let first: BTreeSet<_> = names[..list.len()].iter().collect();
        assert_eq!(first, list.iter().collect());
        assert_ne!(names[..list.len()], list);
        assert_eq!(names[list.len()], format!("New {}", list[0]));
        assert_eq!(names[2 * list.len()], format!("New {} 2", list[0]));
    }

    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("names-long.json");
    game.save(&path).unwrap();
    let resumed = Session::load(&path, RULES).unwrap();
    assert_eq!(own_names(&resumed), names[0]);
    assert_eq!(resumed.world().observe(), game.world().observe());
    assert_eq!(resumed.replay(RULES).unwrap(), game.world().observe());
}

#[test]
fn a_city_founded_after_loading_gets_the_name_it_would_have_had() {
    let settlers = [6, 1];
    let mut game = Session::new(definition(row(3, &settlers)), RULES).unwrap();
    found(&mut game, 1..=3);
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("names-midway.json");
    game.save(&path).unwrap();
    let mut resumed = Session::load(&path, RULES).unwrap();
    for game in [&mut game, &mut resumed] {
        found(game, 4..=6);
    }
    assert_eq!(own_names(&resumed), own_names(&game));
    let (_, uninterrupted) = everyone_founds(row(3, &settlers), &settlers);
    assert_eq!(own_names(&resumed), uninterrupted[0]);
}

#[test]
fn a_save_with_two_cities_of_one_name_is_refused() {
    let settlers = [2, 1];
    let mut game = Session::new(definition(row(3, &settlers)), RULES).unwrap();
    found(&mut game, 1..=2);
    let names = own_names(&game);
    game.play(HUMAN, &Order::EndTurn).unwrap();
    found(&mut game, [1]);
    let foreign = own_names(&game).remove(0);
    let saved = serde_json::to_string(&game.world().position()).unwrap();
    let restored = |text: &str| {
        let position: Position = serde_json::from_str(text).unwrap();
        let rules = Content::load(RULES).unwrap();
        World::restore(&definition(row(3, &settlers)), rules, position)
    };
    assert!(restored(&saved).is_ok());
    for repeated in [&names[1], &foreign] {
        let problem = restored(&saved.replace(repeated, &names[0])).unwrap_err();
        assert!(problem.contains(&names[0]), "{problem}");
    }
}

#[test]
fn the_seed_decides_the_order_after_the_first_city() {
    let settlers = [20, 20];
    let named = |seed| everyone_founds(row(seed, &settlers), &settlers).1;
    assert_eq!(named(5), named(5));
    for (names, others) in named(5).iter().zip(named(6)) {
        assert_eq!(names[0], others[0]);
        assert_ne!(names[1..], others[1..]);
    }
}

#[test]
fn over_many_seeds_every_name_is_as_likely_early_as_late() {
    const PER_CELL: u64 = 10;
    let list = listed("egypt");
    let later = list.len() - 1;
    let count = list.len() as u32;
    let mut counts = BTreeMap::new();
    for seed in 0..PER_CELL * later as u64 {
        let rules = Content::load(RULES).unwrap();
        let mut world = World::new(&definition(row(seed, &[count])), rules).unwrap();
        for settler in (1..=count).map(UnitId) {
            world.apply(&Order::FoundCity { settler }).unwrap();
        }
        let cities = world.observe().cities;
        for (place, city) in cities.into_iter().enumerate().skip(1) {
            *counts.entry((place, city.name)).or_insert(0) += 1;
        }
    }
    let expected = PER_CELL as f64;
    let cells = (1..=later).flat_map(|place| list[1..].iter().map(move |name| (place, name)));
    let spread: f64 = cells
        .map(|(place, name)| {
            let seen = counts.get(&(place, name.clone())).copied().unwrap_or(0);
            (f64::from(seen) - expected).powi(2) / expected
        })
        .sum();
    let spread = spread * (later - 1) as f64 / later as f64;
    let freedom = ((later - 1) * (later - 1)) as f64;
    let tolerance = 4.0 * (2.0 * freedom).sqrt();
    println!("spread {spread:.0}, expected {freedom:.0} within {tolerance:.0}");
    assert!((spread - freedom).abs() < tolerance);
}

#[test]
fn a_later_city_looks_the_same_however_many_more_there_are() {
    let seen_after = |others: u32| {
        let mut world = row(9, &[2, 12]);
        let beside_the_second_site = at(3 * APART + 2);
        world["units"][0] = json!({
            "owner":HUMAN,"id":2,"kind":"scout","at":beside_the_second_site
        });
        let mut game = Session::new(definition(world), RULES).unwrap();
        game.play(HUMAN, &Order::EndTurn).unwrap();
        found(&mut game, [12, 2]);
        found(&mut game, 5..5 + others);
        let owned = own_names(&game);
        game.play(RIVAL, &Order::EndTurn).unwrap();
        (game.world().observe(), owned)
    };
    let (few, two) = seen_after(0);
    let (many, nine) = seen_after(7);
    assert_eq!((two.len(), nine.len()), (2, 9));
    assert_eq!(few, many);
    let tiles = few.map.tiles.values();
    let seen: Vec<_> = tiles
        .filter_map(|seen| seen.foreign_city.as_ref())
        .collect();
    assert_eq!(seen, [&two[1]]);
}

#[test]
fn seats_choose_a_civilization_or_take_the_next_free_one() {
    let settlers = [1, 1, 1, 1];
    let mut world = row(1, &settlers);
    world["civilization"] = json!("phoenicia");
    let (_, names) = everyone_founds(world.clone(), &settlers);
    let first: Vec<_> = names.iter().map(|names| names[0].as_str()).collect();
    assert_eq!(first[..2], ["Tyre", "Memphis"]);
    assert_eq!(distinct(&names), 4);

    let settlers = [40; 4];
    let (_, names) = everyone_founds(row(1, &settlers), &settlers);
    assert_eq!(distinct(&names), 160);

    world["rivals"][1]["civilization"] = json!("atlantis");
    let scenario = json!({"world": world, "steps": []});
    assert_rejected(
        "rivals[1].civilization",
        run_text("unknown-civilization", &scenario.to_string()),
    );
}

#[test]
fn an_empire_is_named_only_once_met() {
    let mut world = row(1, &[1, 1]);
    world["map"]["columns"] = json!(12);
    world["units"] = json!([
        {"owner":HUMAN,"id":2,"kind":"scout","at":at(1)},
        {"owner":RIVAL,"id":1,"kind":"settler","at":at(7)}
    ]);
    let mut game = Session::new(definition(world), RULES).unwrap();
    let own = (HUMAN, "egypt".to_owned());
    let met = (RIVAL, "phoenicia".to_owned());
    assert_eq!(game.world().observe().civilizations, [own.clone()].into());
    let path = (2..=5).map(at).collect();
    let unit = UnitId(2);
    game.play(HUMAN, &Order::Move { unit, path }).unwrap();
    assert_eq!(game.world().observe().civilizations, [own, met].into());
}

#[test]
fn a_bad_civilization_is_refused_by_field() {
    let refused = |change: &dyn Fn(&mut Value)| {
        let mut rules: Value = serde_json::from_str(RULES).unwrap();
        change(&mut rules["entries"]);
        Content::load(&rules.to_string()).unwrap_err()
    };
    let edited = |field: &str, value: Value| {
        refused(&|entries| {
            entries["phoenicia"]["source"]["civilization"][field] = value.clone();
        })
    };
    let of = "entries.phoenicia.source.civilization";
    for (field, value, named) in [
        ("name", json!(" "), "name"),
        ("cities", json!([]), "cities"),
        ("cities", json!(["Tyre", ""]), "cities[1]"),
        ("cities", json!(["Tyre", "Sidon", "Tyre"]), "cities[2]"),
        ("cities", json!(["Memphis"]), "cities[0]"),
        ("cities", json!(["New Tyre"]), "cities[0]"),
        ("cities", json!(["Tyre", "Tyre 2"]), "cities[1]"),
        ("sources", json!([]), "sources"),
    ] {
        let problem = edited(field, value);
        assert!(problem.starts_with(&format!("{of}.{named}: ")), "{problem}");
    }
    let effect = json!([{"kind":{"yield":"gold"},"amount":{"flat":1}}]);
    let problem = refused(&|entries| entries["egypt"]["effects"] = effect.clone());
    assert!(problem.starts_with("entries.egypt.effects: "), "{problem}");
    let problem = refused(&|entries| {
        let entries = entries.as_object_mut().unwrap();
        entries.retain(|_, entry| entry["source"].get("civilization").is_none());
    });
    assert!(problem.contains("no civilization"), "{problem}");
}
