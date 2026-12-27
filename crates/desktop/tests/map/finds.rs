use std::fs;

use desktop::{Command, Selection};
use eframe::egui::{Key, Vec2};
use serde_json::{Value, json};
use session::Session;
use sim::{Hex, Improvement, Order, UnitId};

use crate::improvements::{darkness, disc_on, symbol_on};
use crate::measure::{Pair, measure, open_both_under};
use crate::real_window::photograph;
use crate::table::{Hands, Table, fresh_folder};
use crate::window::LAPTOP as LAPTOP_SCREEN;
use crate::{HUMAN, LAPTOP, MONITOR, zoom_to};

const SHIPPED: &str = include_str!("../../../../content/rules.json");
const SCOUT: UnitId = UnitId(2);
const WORKER: UnitId = UnitId(3);
const HOME: Hex = hex(4, 2);
const VINES: Hex = hex(5, 2);
const RUINS: Hex = hex(6, 3);
const ETNA: Hex = hex(6, 1);
const DIFFERENT: f32 = 0.15;
const GUIDE_MARGIN: f32 = 14.0;
const DEPOSITS: [(Hex, &str, &str); 8] = [
    (hex(3, 1), "hill", "iron"),
    (hex(4, 1), "plain", "horses"),
    (hex(5, 1), "hill", "coal"),
    (hex(3, 2), "hill", "saltpeter"),
    (hex(2, 2), "plain", "oil"),
    (hex(3, 3), "hill", "uranium"),
    (hex(4, 3), "hill", "silver"),
    (hex(5, 3), "plain", "wheat"),
];

const fn hex(column: u16, row: u16) -> Hex {
    Hex { column, row }
}

fn country(seed: u64) -> Session {
    let deposits = DEPOSITS
        .map(|(at, terrain, resource)| json!({"at": at, "terrain": terrain, "resource": resource}));
    let others = [
        json!({"at": VINES, "resource": "wine", "improvement": "farm", "yields": {"food": 2}}),
        json!({"at": RUINS, "ruins": true}),
        json!({
            "at": ETNA, "terrain": "mountain", "wonder": "mount_etna",
            "yields": {"food": 3, "production": 2}
        }),
    ];
    let tiles: Vec<Value> = deposits.into_iter().chain(others).collect();
    let world = json!({
        "seed": seed,
        "map": {"columns": 9, "rows": 5, "tiles": tiles},
        "city_center": {"food": 3, "production": 10}, "buildings": [],
        "sources": ["canals"],
        "settler": {"id": 1, "at": HOME},
        "units": [
            {"owner": 1, "id": SCOUT, "kind": "scout", "at": hex(6, 2)},
            {"owner": 1, "id": WORKER, "kind": "worker", "at": VINES}
        ]
    });
    let mut game = Session::new(serde_json::from_value(world).unwrap(), SHIPPED).unwrap();
    let settler = UnitId(1);
    game.play(HUMAN, &Order::FoundCity { settler }).unwrap();
    game
}

fn opened(name: &str, game: &Session, size: Vec2) -> Table {
    let folder = fresh_folder(name);
    fs::create_dir_all(&folder).unwrap();
    game.save(&folder.join("quicksave.json")).unwrap();
    let mut table = Table::open_under(SHIPPED, folder, size);
    table.key(Key::F9);
    table
}

struct Trove {
    game: Session,
    marks: Vec<(Hex, String)>,
}

fn trove() -> Trove {
    let rules: Value = serde_json::from_str(SHIPPED).unwrap();
    let entries = rules["entries"].as_object().unwrap();
    let terrain_for = |resource: &Value| {
        let improvement = resource["improvement"].as_str().unwrap();
        entries[improvement]["source"]["improvement"]["terrain"].clone()
    };
    let resources = entries.iter().filter_map(|(id, entry)| {
        let resource = entry["source"].get("resource")?;
        Some((
            id.as_str(),
            json!({"terrain": terrain_for(resource), "resource": id}),
        ))
    });
    let others = [
        ("ruins", json!({"ruins": true})),
        (
            "mount_etna",
            json!({"terrain": "mountain", "wonder": "mount_etna"}),
        ),
    ];
    let has_scout = |at: &Hex| at.column % 3 == 2;
    let spots = || (0..).map(|index| hex(1 + index % 9, 1 + index / 9));
    let mut marks = Vec::new();
    let mut tiles = Vec::new();
    let free = spots().filter(|at| !has_scout(at));
    for (at, (find, mut tile)) in free.zip(resources.chain(others)) {
        tile["at"] = json!(at);
        tiles.push(tile);
        marks.push((at, find.to_string()));
    }
    assert_eq!(marks.len(), 42);
    let settler = hex(5, 4);
    let scouts = spots()
        .take(9 * 7)
        .filter(|at| has_scout(at) && *at != settler);
    let scouts = (2..).zip(scouts);
    let scouts = scouts.map(|(id, at)| json!({"owner": 1, "id": id, "kind": "scout", "at": at}));
    let world = json!({
        "map": {"columns": 12, "rows": 9, "tiles": tiles},
        "city_center": {}, "buildings": [],
        "settler": {"id": 1, "at": settler},
        "units": scouts.collect::<Vec<_>>()
    });
    let game = Session::new(serde_json::from_value(world).unwrap(), SHIPPED).unwrap();
    Trove { game, marks }
}

#[test]
fn every_resource_and_kind_of_find_has_its_own_mark() {
    let Trove { game, marks } = trove();
    let table = opened("find-marks", &game, LAPTOP);
    let symbols: Vec<_> = marks.iter().map(|(at, _)| symbol_on(&table, *at)).collect();
    for (index, symbol) in symbols.iter().enumerate() {
        let find = &marks[index].1;
        assert!(!symbol.is_empty(), "{find}");
        assert!(!symbols[..index].contains(symbol), "{find}");
    }
}

#[test]
fn a_worker_on_a_farmed_vineyard_is_offered_the_plantation_first() {
    for (name, hands) in [("pointer", Hands::Pointer), ("keyboard", Hands::Keyboard)] {
        let mut table = opened(&format!("vines-{name}"), &country(1), LAPTOP);
        table.point(hands, VINES);
        assert!(table.reads("Wine, needs a plantation"));
        table.select(hands, VINES, Selection::Unit(WORKER));
        assert!(table.has_button("Build a plantation in 3 turns"));
        assert!(table.reads("Replaces the farm"));
        for elsewhere in ["Pasture", "Camp", "Quarry", "Well"] {
            assert!(!table.reads(&format!("{elsewhere}:")), "{elsewhere}");
        }
        let plant = Command::Play(Order::Improve {
            worker: WORKER,
            improvement: Improvement::named("plantation"),
        });
        assert_eq!(table.key(Key::I), [plant]);
    }
}

#[test]
fn ruins_and_a_natural_wonder_say_what_they_are_and_what_was_found() {
    let mut told = Vec::new();
    for seed in 0..30 {
        let mut table = opened(&format!("ruins-{seed}"), &country(seed), LAPTOP);
        table.point(Hands::Keyboard, ETNA);
        assert!(table.reads("Mount Etna") && table.reads("Natural wonder, worked as it is"));
        table.point(Hands::Keyboard, RUINS);
        assert!(table.reads("Ruins, for the first unit to enter"));
        for find in ["Hoard", "Charts", "Tablets", "Relics", "Survivors"] {
            assert!(!table.reads(find), "{find} shows before anyone enters");
        }
        let mut game = country(seed);
        let path = vec![RUINS];
        game.play(HUMAN, &Order::Move { unit: SCOUT, path })
            .unwrap();
        let mut table = opened(&format!("ruins-after-{seed}"), &game, LAPTOP);
        table.point(Hands::Keyboard, RUINS);
        assert!(!table.reads("Ruins, for the first unit to enter"));
        table.key(Key::L);
        assert!(table.has_button("Found Mount Etna, a natural wonder"));
        let texts = table.texts().into_iter().map(|(text, _)| text);
        told.extend(texts.filter(|text| text.contains("in the ruins")));
    }
    told.sort();
    told.dedup();
    assert_eq!(
        told,
        [
            "Charts in the ruins: a map of the land within 5 hexes",
            "Hoard in the ruins: 30 gold",
            "Relics in the ruins: 10 culture",
            "Survivors in the ruins: 1 citizen for the capital",
            "Tablets in the ruins: 12 science",
        ]
    );
}

#[test]
fn the_guide_explains_every_mark_without_scrolling() {
    for (name, size) in [("laptop", LAPTOP), ("monitor", MONITOR)] {
        let mut table = opened(&format!("guide-finds-{name}"), &country(1), size);
        table.key(Key::F1);
        table.key(Key::F1);
        let window = table.harness.ctx.content_rect();
        let texts = table.texts();
        for title in [
            "Iron",
            "Horses",
            "Coal",
            "Saltpeter",
            "Oil",
            "Uranium",
            "Wine",
            "Silk",
            "Wheat",
            "Desert",
            "Oasis",
            "Natural wonder",
            "Ruins",
            "Farm",
            "Mine",
            "Good city site",
        ] {
            let shown: Vec<_> = texts.iter().filter(|(text, _)| text == title).collect();
            assert_eq!(shown.len(), 1, "{name}: {title}");
        }
        let last = texts
            .iter()
            .find(|(text, _)| text.starts_with("Pale lines"));
        let last = last.unwrap().1;
        println!("{name}: guide ends at {last:?} in {window:?}");
        assert!(window.shrink(GUIDE_MARGIN).contains_rect(last), "{name}");
        for (text, rect) in &texts {
            assert!(window.contains_rect(*rect), "{name}: {text} at {rect}");
        }
    }
}

#[test]
fn the_guide_turns_its_page_by_button_and_by_key() {
    let controls = "Next decision, then end the turn";
    let land = "Natural wonder";
    let mut table = opened("guide-pages", &country(1), LAPTOP);
    for (press, shows, hides) in [("Guide", controls, land), ("Map", land, controls)] {
        table.push(press);
        assert!(table.reads(shows) && !table.reads(hides), "{press}");
    }
    table.push("Guide");
    assert!(!table.reads(controls) && !table.reads(land));
    for (shows, hides) in [(controls, land), (land, controls)] {
        table.key(Key::F1);
        assert!(table.reads(shows) && !table.reads(hides));
    }
    table.key(Key::F1);
    assert!(!table.reads(controls) && !table.reads(land));
}

#[test]
#[ignore = "needs a graphics device and the window-check shell"]
fn real_window_shows_finds_apart_in_gray() {
    let Trove { game, marks } = trove();
    let Pair {
        mut stage,
        mut table,
        ..
    } = open_both_under(SHIPPED, "window-trove", &game, LAPTOP_SCREEN);
    table.key(Key::V);
    zoom_to(&mut table, 2);
    let capture = photograph(&stage, "finds-trove");
    let inked: Vec<_> = marks
        .iter()
        .map(|(at, _)| darkness(&capture, disc_on(&table, *at)))
        .collect();
    let mut pairs = Vec::new();
    for (index, mark) in inked.iter().enumerate() {
        let find = &marks[index].1;
        let ink = mark.iter().filter(|&&dark| dark).count() as f32 / mark.len() as f32;
        assert!(ink > 0.1 && ink < 0.7, "{find}: {ink}");
        for (other, earlier) in inked[..index].iter().enumerate() {
            let apart = mark.iter().zip(earlier).filter(|(a, b)| a != b).count();
            pairs.push((apart as f32 / mark.len() as f32, &marks[other].1, find));
        }
    }
    pairs.sort_by(|(one, ..), (other, ..)| one.total_cmp(other));
    println!("closest marks: {:?}", &pairs[..12]);
    assert!(pairs[0].0 > DIFFERENT, "{:?}", pairs[0]);
    assert!(stage.close_game(), "the game closed cleanly");
}

#[test]
#[ignore = "needs a graphics device and the window-check shell"]
fn real_window_reads_the_worker_and_the_guide_under_the_shipped_rules() {
    let Pair {
        mut stage,
        mut table,
        ..
    } = open_both_under(SHIPPED, "window-finds", &country(1), LAPTOP_SCREEN);
    table.select(Hands::Keyboard, VINES, Selection::Unit(WORKER));
    measure(&stage, &mut table, "finds-worker");
    table.key(Key::F1);
    table.key(Key::F1);
    measure(&stage, &mut table, "finds-guide");
    assert!(stage.close_game(), "the game closed cleanly");
}
