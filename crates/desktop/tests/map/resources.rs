use desktop::Selection;
use eframe::egui::epaint::CircleShape;
use eframe::egui::{Color32, Key, Shape};
use serde_json::{Value, json};
use session::Session;
use sim::{CityId, Hex, Order, UnitId};

use crate::improvements::{darkness, disc_on, symbol_on};
use crate::measure::{Pair, measure, open_both_under};
use crate::table::{Hands, RULES, Table};
use crate::window::LAPTOP as LAPTOP_SCREEN;
use crate::{HUMAN, LAPTOP, opened};

const PASS: &str = include_str!("../../../../scenarios/closed-pass.json");
const WORKER: UnitId = UnitId(2);
const CAPITAL: CityId = CityId(1);
const HOME: Hex = hex(4, 2);
const IRON: Hex = hex(4, 3);
const SILVER: Hex = hex(3, 1);
const WHEAT: Hex = hex(5, 1);
const MINE: Hex = hex(4, 1);
const INK: Color32 = Color32::from_rgb(0x1c, 0x28, 0x33);
const PAPER: Color32 = Color32::from_rgb(0xf0, 0xf2, 0xea);
const DIFFERENT: f32 = 0.15;

const fn hex(column: u16, row: u16) -> Hex {
    Hex { column, row }
}

fn land() -> Session {
    let tiles = json!([
        {"at": IRON, "terrain": "hill", "yields": {"production": 1}, "resource": "iron"},
        {"at": SILVER, "terrain": "hill", "resource": "silver"},
        {"at": WHEAT, "resource": "wheat"},
        {"at": MINE, "terrain": "hill", "improvement": "mine"}
    ]);
    let world = json!({
        "map": {"columns": 9, "rows": 5, "tiles": tiles},
        "city_center": {"food": 3, "production": 10}, "buildings": [],
        "sources": ["stone_cutting"],
        "settler": {"id": 1, "at": HOME},
        "units": [{"owner": 1, "id": WORKER, "kind": "worker", "at": IRON}]
    });
    let mut game = Session::new(serde_json::from_value(world).unwrap(), RULES).unwrap();
    let settler = UnitId(1);
    game.play(HUMAN, &Order::FoundCity { settler }).unwrap();
    game
}

fn mark(table: &Table, at: Hex) -> (Color32, Color32) {
    let disc = disc_on(table, at);
    let is_disc = |circle: &CircleShape| {
        circle.center == disc.center() && (2.0 * circle.radius - disc.width()).abs() < 0.01
    };
    let shapes = table.shapes().into_iter();
    let mut circles = shapes.filter_map(|(shape, _)| match shape {
        Shape::Circle(circle) if is_disc(&circle) => Some(circle),
        _ => None,
    });
    let circle = circles.next().unwrap();
    (circle.fill, circle.stroke.color)
}

#[test]
fn a_deposit_is_ringed_and_turns_dark_when_its_improvement_is_done() {
    let mut table = opened("deposits", &land(), LAPTOP);
    for at in [IRON, SILVER, WHEAT] {
        assert_eq!(mark(&table, at), (PAPER, INK), "{at}");
    }
    assert_ne!(mark(&table, MINE).1, INK);
    let symbols = [IRON, SILVER, WHEAT, MINE].map(|at| symbol_on(&table, at));
    for (index, symbol) in symbols.iter().enumerate() {
        assert!(!symbol.is_empty());
        assert!(!symbols[..index].contains(symbol));
    }
    table.select(Hands::Keyboard, IRON, Selection::Unit(WORKER));
    table.push("Build a mine in 3 turns");
    for _ in 0..3 {
        table.end_turn(Hands::Keyboard);
    }
    assert_eq!(mark(&table, IRON), (INK, INK));
    assert_eq!(symbol_on(&table, IRON), symbols[0]);
}

#[test]
fn the_panels_follow_iron_from_the_hill_to_the_unit_that_takes_it() {
    for (name, hands) in [("pointer", Hands::Pointer), ("keyboard", Hands::Keyboard)] {
        let mut table = opened(&format!("iron-{name}"), &land(), LAPTOP);
        table.point(hands, IRON);
        assert!(table.reads("Iron, needs a mine"));
        table.select(hands, HOME, Selection::City(CAPITAL));
        assert!(table.reads("Swordsman: No iron to spare here."));
        table.key(Key::Escape);

        table.select(hands, IRON, Selection::Unit(WORKER));
        assert!(table.reads("+2 production") && table.reads("+1 production from iron"));
        table.push("Build a mine in 3 turns");
        for _ in 0..3 {
            table.end_turn(hands);
        }
        table.point(hands, IRON);
        assert!(table.reads("Iron") && !table.reads("Iron, needs a mine"));

        table.select(hands, HOME, Selection::City(CAPITAL));
        assert!(table.reads("1 of 1 iron spare"));
        assert_eq!(table.described("Add Swordsman"), "3 turns, −1 iron");
        table.push("Add Swordsman");
        assert!(table.reads("0 of 1 iron spare"));
        assert!(table.reads("Swordsman: No iron to spare here."));
        assert!(!table.has_button("Add Swordsman"));
    }
}

fn two_cities(tiles: Value, sources: Value) -> Session {
    let world = json!({
        "map": {"columns": 9, "rows": 5, "tiles": tiles},
        "city_center": {"food": 3, "production": 10}, "buildings": [], "sources": sources,
        "settler": {"id": 1, "at": hex(1, 2)},
        "cities": [{"owner": 1, "at": hex(1, 2)}, {"owner": 1, "at": hex(6, 2)}]
    });
    Session::new(serde_json::from_value(world).unwrap(), RULES).unwrap()
}

#[test]
fn every_swordsman_shows_the_iron_it_takes() {
    let mine = |at| json!({"at": at, "terrain": "hill", "improvement": "mine", "resource": "iron"});
    let game = two_cities(json!([mine(hex(1, 1)), mine(hex(1, 3))]), json!([]));
    let mut table = opened("two-swordsmen", &game, LAPTOP);
    table.select(Hands::Keyboard, hex(1, 2), Selection::City(CAPITAL));
    for spare in [2, 1] {
        assert!(table.reads(&format!("{spare} of 2 iron spare")));
        assert!(table.described("Add Swordsman").ends_with("−1 iron"));
        table.push("Add Swordsman");
    }
    assert!(table.reads("0 of 2 iron spare"));
    assert!(!table.has_button("Add Swordsman"));
}

#[test]
fn the_empire_panel_tells_shared_resources_from_those_of_a_city_cut_off() {
    let mine =
        |at, kind| json!({"at": at, "terrain": "hill", "improvement": "mine", "resource": kind});
    let tiles = json!([mine(hex(6, 1), "iron"), mine(hex(6, 3), "silver")]);
    let table = opened("two-pools", &two_cities(tiles, json!([])), LAPTOP);
    let name = &table.app().view().observation.cities[1].name;
    assert!(table.reads(&format!("Only in {name}")));
    assert!(table.reads("1 of 1 iron spare") && table.reads("1 silver"));
    assert!(!table.reads("0 silver") && !table.reads("0 of 0") && !table.reads("Shared"));

    let tiles = json!([mine(hex(1, 1), "iron"), mine(hex(6, 3), "silver")]);
    let table = opened("shared-pool", &two_cities(tiles, json!([])), LAPTOP);
    assert!(table.reads("Shared") && table.reads("Only in"));
}

#[test]
fn a_city_on_iron_names_the_technology_it_still_needs() {
    let tiles = json!([{"at": hex(1, 2), "terrain": "hill", "resource": "iron"}]);
    for (name, sources, text) in [
        ("locked", json!([]), "Iron, needs Stone cutting"),
        ("known", json!(["stone_cutting"]), "1 of 1 iron spare"),
    ] {
        let game = two_cities(tiles.clone(), sources);
        let mut table = opened(&format!("city-on-iron-{name}"), &game, LAPTOP);
        table.point(Hands::Keyboard, hex(1, 2));
        assert!(table.reads(text), "{name}");
        assert_eq!(table.reads("Iron, needs"), name == "locked");
    }
}

fn cut_off() -> Session {
    let scenario: Value = serde_json::from_str(PASS).unwrap();
    let world = serde_json::from_value(scenario["world"].clone()).unwrap();
    let mut game = Session::new(world, RULES).unwrap();
    let mut give = |order: Value| {
        let actor = game.world().map().actor;
        let order: Order = serde_json::from_value(order).unwrap();
        game.play(actor, &order).unwrap();
    };
    give(json!({"set_production": {"city": 2, "queue": ["swordsman"]}}));
    for order in [
        json!("end_turn"),
        json!("end_turn"),
        json!("end_turn"),
        json!({"withdraw_passage": {"link": "5,2>4,2", "empire": 1}}),
        json!("end_turn"),
    ] {
        give(order);
    }
    game
}

#[test]
fn a_city_cut_off_from_its_iron_says_what_it_waits_for() {
    let mut table = opened("cut-off", &cut_off(), LAPTOP);
    let city = &table.app().view().observation.cities[1];
    let (at, name) = (city.at, city.name.clone());
    let lost = format!("{name} lost 3 production: Swordsman is short of iron");
    table.key(Key::L);
    assert!(table.has_button(&lost));
    table.key(Key::Escape);
    table.select(Hands::Keyboard, at, Selection::City(CityId(2)));
    assert!(table.reads("1 iron too few"));
    assert!(table.reads("Swordsman: 3 of 30, waiting for iron"));
}

#[test]
#[ignore = "needs a graphics device and the window-check shell"]
fn real_window_shows_deposits_apart_in_gray() {
    let game = land();
    let Pair {
        mut stage,
        mut table,
        ..
    } = open_both_under(RULES, "window-resources", Some(&game), LAPTOP_SCREEN);
    table.key(Key::F9);
    table.select(Hands::Keyboard, HOME, Selection::City(CAPITAL));
    table.key(Key::Escape);
    measure(&stage, &mut table, "resources-map");
    let capture = stage.capture();
    let marks = [IRON, SILVER, WHEAT, MINE].map(|at| darkness(&capture, disc_on(&table, at)));
    for (index, mark) in marks.iter().enumerate() {
        let ink = mark.iter().filter(|&&dark| dark).count() as f32 / mark.len() as f32;
        println!("mark {index}: {:.0}% ink", ink * 100.0);
        assert!(ink > 0.1 && ink < 0.7);
        for (other, earlier) in marks[..index].iter().enumerate() {
            let apart = mark.iter().zip(earlier).filter(|(a, b)| a != b).count();
            let apart = apart as f32 / mark.len() as f32;
            println!("marks {other} and {index} differ by {apart:.2}");
            assert!(apart > DIFFERENT);
        }
    }
    table.select(Hands::Keyboard, IRON, Selection::Unit(WORKER));
    table.push("Build a mine in 3 turns");
    for _ in 0..3 {
        table.end_turn(Hands::Keyboard);
    }
    table.point(Hands::Pointer, IRON);
    table.key(Key::Escape);
    measure(&stage, &mut table, "resources-connected");
    let capture = stage.capture();
    let dark = darkness(&capture, disc_on(&table, IRON));
    let ink = dark.iter().filter(|&&dark| dark).count() as f32 / dark.len() as f32;
    println!("connected iron: {:.0}% ink", ink * 100.0);
    assert!(ink > 0.5);
    table.key(Key::F1);
    measure(&stage, &mut table, "resources-guide");
    assert!(stage.close_game(), "the game closed cleanly");
}
