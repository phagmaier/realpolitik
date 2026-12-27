#[allow(dead_code)]
#[path = "../first_cities/measure.rs"]
mod measure;
#[allow(dead_code)]
#[path = "../first_cities/table.rs"]
mod table;
#[allow(dead_code)]
#[path = "../first_cities/window.rs"]
mod window;

use desktop::{Command, Selection};
use eframe::egui::{
    Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Rect, TouchPhase, Vec2,
    vec2,
};
use measure::{Pair, measure, open_both_under};
use serde_json::{Value, json};
use session::Session;
use sim::{ActorId, CityId, Hex, Order, UnitKind};
use table::{Hands, RULES, Table, fresh_folder, overlapping, title};
use window::{Gesture, LAPTOP, MONITOR};

const HUMAN: ActorId = ActorId(1);
const CAPITAL: CityId = CityId(1);
const SECOND: CityId = CityId(2);
const CENTER: Hex = Hex { column: 3, row: 4 };
const MARKET: Hex = Hex { column: 3, row: 3 };
const SIZES: [Vec2; 2] = [vec2(1128.0, 752.0), vec2(1920.0, 1080.0)];

fn rules() -> String {
    let mut rules: Value = serde_json::from_str(RULES).unwrap();
    let entries = &mut rules["entries"];
    entries["upkeep"] = json!({
        "source": {"upkeep": {"free_units": 4, "gold_per_unit": 1, "road_hexes_per_gold": 2}},
        "effects": []
    });
    for (building, upkeep) in [("workshop", 1), ("bellows", 2)] {
        entries[building]["source"]["building"]["upkeep"] = json!(upkeep);
    }
    rules.to_string()
}

fn hex(column: u16, row: u16) -> Hex {
    Hex { column, row }
}

fn definition(center_gold: u32) -> Value {
    let units = [
        (2, "scout"),
        (3, "warrior"),
        (4, "worker"),
        (5, "worker"),
        (6, "worker"),
    ];
    let units =
        units.map(|(id, kind)| json!({"owner": 1, "id": id, "kind": kind, "at": hex(2 * id, 0)}));
    json!({
        "map": {"columns": 16, "rows": 9, "tiles": [
            {"at": MARKET, "yields": {"gold": 1}},
            {"at": hex(2, 5), "road": "complete"}, {"at": hex(3, 5), "road": "complete"}
        ]},
        "city_center": {"food": 8, "gold": center_gold, "production": 1}, "buildings": [],
        "settler": {"id": 1, "at": hex(0, 0)},
        "cities": [
            {"owner": 1, "at": CENTER, "population": 4, "buildings": ["workshop", "bellows"]},
            {"owner": 1, "at": hex(11, 4), "buildings": ["workshop"]}
        ],
        "units": units
    })
}

fn empire(center_gold: u32) -> Session {
    let world = serde_json::from_value(definition(center_gold)).unwrap();
    let mut game = Session::new(world, &rules()).unwrap();
    let queue = vec!["storehouse".to_owned()];
    let order = Order::SetProduction {
        city: CAPITAL,
        queue,
    };
    game.play(HUMAN, &order).unwrap();
    game
}

fn opened(name: &str, game: Session, size: Vec2) -> Table {
    let mut table = Table::open_under(&rules(), fresh_folder(name), size);
    table.start(game);
    table
}

fn below(table: &Table, top: &str) -> Vec<String> {
    let texts = table.texts();
    let heading = texts.iter().find(|(text, _)| text == top);
    let heading = heading.unwrap_or_else(|| panic!("no {top}")).1;
    let column = Rect::from_x_y_ranges(
        heading.left() - 4.0..=heading.left() + 262.0,
        heading.bottom()..=f32::INFINITY,
    );
    let mut lines = texts;
    lines.retain(|(_, rect)| column.contains(rect.center()));
    lines.sort_by(|a, b| {
        (a.1.center().y, a.1.left())
            .partial_cmp(&(b.1.center().y, b.1.left()))
            .unwrap()
    });
    lines.into_iter().map(|(text, _)| text).collect()
}

fn is_painted(table: &Table, wanted: &str) -> bool {
    let window = table.harness.ctx.content_rect();
    let mut painted = table.painted().into_iter();
    painted.any(|(text, rect)| text == wanted && window.contains_rect(rect))
}

#[test]
fn a_shortfall_is_announced_before_the_turn_ends_and_told_afterwards() {
    for (index, size) in SIZES.into_iter().enumerate() {
        let mut table = opened(&format!("shortfall-{index}"), empire(3), size);
        assert_eq!(table.app().view().observation.gold.hundredths(), 0);
        assert!(table.reads("Too little gold next turn: Bellows in Memphis closes."));
        table.push("Empire gold");
        let lines = below(&table, "Gold each turn");
        let shown = |wanted: &[&str]| {
            let found = lines.windows(wanted.len()).any(|lines| lines == wanted);
            assert!(found, "{wanted:?} in {lines:?}");
        };
        shown(&[
            "Units beyond 4",
            "−3",
            "Roads on your land",
            "−1",
            "Total",
            "−1",
        ]);
        shown(&[
            "Bellows in Memphis",
            "−2",
            "Workshop in Oxyrynchus",
            "−1",
            "Workshop in Memphis",
            "−1",
        ]);
        assert!(is_painted(&table, "Workshop in Memphis"));
        table.key(Key::Escape);

        table.end_turn(Hands::Pointer);
        assert!(table.has_button("Too little gold: Bellows in Memphis closed"));
        table.select(Hands::Keyboard, CENTER, Selection::City(CAPITAL));
        assert!(table.reads("Closed for lack of gold: Bellows"));
        table.push("City gold");
        assert!(table.reads("Workshop upkeep"));
        assert!(!table.reads("Bellows upkeep"));
        assert_eq!(overlapping(&table.painted()), None);
    }
}

#[test]
fn a_solvent_empire_is_not_warned() {
    let table = opened("solvent", empire(20), SIZES[0]);
    assert!(!table.reads("Too little gold"));
    assert!(!table.reads("Closed for lack"));
}

fn rich() -> Session {
    let mut game = empire(60);
    game.play(HUMAN, &Order::EndTurn).unwrap();
    game
}

#[test]
fn gold_buys_units_and_invests_once_by_pointer_and_by_keyboard() {
    for hands in [Hands::Pointer, Hands::Keyboard] {
        let mut table = opened(&format!("spending-{hands:?}"), rich(), SIZES[0]);
        let invest = Order::Invest {
            city: CAPITAL,
            building: "storehouse".into(),
        };
        let buy = |product: &str| Order::BuyUnit {
            city: CAPITAL,
            product: product.into(),
        };
        let gold = |table: &Table| table.app().view().observation.gold.hundredths();
        let mut left = gold(&table);
        for (order, price) in [(invest, 15), (buy("worker"), 54)] {
            let sent = table.give(hands, &order);
            assert_eq!(sent, [Command::Play(order)]);
            left -= price * 100;
            assert_eq!(gold(&table), left);
        }
        assert!(table.reads("gold invested"));
        assert!(table.has_button("Memphis invested 15 gold in Storehouse"));
        assert!(table.has_button("Memphis bought a worker for 54 gold"));
        assert!(table.reads("4.60 of 11"));

        assert!(table.disabled("Buy a settler for 108 gold"));
        table.key(Key::K);
        assert!(table.reads("Not enough gold."));
        table.key(Key::G);
        assert!(table.reads("Gold is already invested in Storehouse."));
        assert_eq!(gold(&table), left);
        let units = &table.app().view().observation.map.units;
        let workers = units.iter().filter(|unit| unit.kind == UnitKind::Worker);
        assert_eq!(workers.count(), 5);
    }
}

#[test]
fn a_choice_shows_what_keeping_it_costs() {
    let mut table = opened("keeping", rich(), SIZES[0]);
    table.select(Hands::Keyboard, CENTER, Selection::City(CAPITAL));
    let worker = table.described("Add Worker");
    assert!(worker.ends_with("−1 gold"), "{worker}");
}

fn queued_in_the_second(game: &mut Session, product: &str) {
    let queue = vec![product.to_owned()];
    let city = SECOND;
    game.play(HUMAN, &Order::SetProduction { city, queue })
        .unwrap();
}

#[test]
fn hurried_gold_is_spent_in_the_city_that_was_shown() {
    let spends = [
        (
            Key::G,
            Order::Invest {
                city: CAPITAL,
                building: "storehouse".into(),
            },
        ),
        (
            Key::H,
            Order::BuyUnit {
                city: CAPITAL,
                product: "worker".into(),
            },
        ),
    ];
    for (key, order) in spends {
        let mut game = rich();
        queued_in_the_second(&mut game, "storehouse");
        let mut table = opened(&format!("hurried-{}", key.name()), game, SIZES[1]);
        table.select(Hands::Keyboard, CENTER, Selection::City(CAPITAL));
        let elsewhere = table.app().projection().center_of(hex(11, 4));
        for _ in 0..2 {
            table.gesture(Gesture::Key(Modifiers::NONE, Key::Num1));
        }
        table.click_with(PointerButton::Primary, elsewhere);
        table.gesture(Gesture::Key(Modifiers::NONE, key));
        let sent = table.settle();
        assert_eq!(sent.last(), Some(&Command::Play(order)));
        assert_eq!(table.app().selection(), Selection::City(SECOND));
    }
}

#[test]
fn investing_in_anything_but_a_building_says_why_not() {
    let mut game = rich();
    queued_in_the_second(&mut game, "worker");
    let mut table = opened("not-a-building", game, SIZES[1]);
    table.select(Hands::Keyboard, hex(11, 4), Selection::City(SECOND));
    table.key(Key::G);
    let notice = "Gold can only be invested in a building in the queue.";
    assert_eq!(table.app().notice(), Some(notice));
    table.push("Remove Worker");
    assert_eq!(table.key(Key::G), []);
    assert_eq!(table.app().notice(), Some(notice));
}

#[test]
fn every_building_that_could_close_is_listed_however_small_the_window() {
    let mut world = definition(3);
    let cities = world["cities"].as_array_mut().unwrap();
    for at in [hex(7, 4), hex(15, 4)] {
        cities.push(json!({"owner": 1, "at": at, "buildings": ["workshop", "bellows"]}));
    }
    let game = Session::new(serde_json::from_value(world).unwrap(), &rules()).unwrap();
    let mut table = opened("every-bill", game, vec2(1128.0, 480.0));
    let seen = &table.app().view().observation;
    let bills = seen.bills(&table.app().view().book).into_iter();
    let names: Vec<_> = bills
        .map(|bill| {
            let mut cities = seen.cities.iter();
            let city = cities.find(|city| city.city == bill.city).unwrap();
            format!("{} in {}", title(&bill.building), city.name)
        })
        .collect();
    assert_eq!(names.len(), 7);
    table.push("Empire gold");
    let listed = below(&table, "Gold each turn");
    let places = names
        .iter()
        .map(|name| listed.iter().position(|line| line == name).unwrap());
    assert!(places.collect::<Vec<_>>().is_sorted());
    let last = names.last().unwrap();
    assert!(!is_painted(&table, last));
    let heading = table.texts().into_iter();
    let heading = heading
        .into_iter()
        .find(|(text, _)| text == "Gold each turn");
    table.gesture(Gesture::Point(heading.unwrap().1.center()));
    table.harness.event(Event::MouseWheel {
        unit: MouseWheelUnit::Point,
        delta: vec2(0.0, -2000.0),
        phase: TouchPhase::Move,
        source: MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    });
    table.harness.run();
    assert!(is_painted(&table, last));
}

#[test]
#[ignore = "needs a graphics device and the window-check shell"]
fn the_treasury_is_legible_in_real_windows() {
    for (name, screen) in [("laptop", LAPTOP), ("monitor", MONITOR)] {
        let prepared = empire(3);
        let title = format!("treasury-{name}");
        let Pair {
            mut stage,
            mut table,
            ..
        } = open_both_under(&rules(), &title, &prepared, screen);
        table.push("Empire gold");
        measure(&stage, &mut table, &format!("{title}-gold"));
        table.key(Key::Escape);
        table.end_turn(Hands::Keyboard);
        table.select(Hands::Keyboard, CENTER, Selection::City(CAPITAL));
        table.push("City gold");
        measure(&stage, &mut table, &format!("{title}-city"));
        assert!(stage.close_game(), "the game closed cleanly");
    }
}
