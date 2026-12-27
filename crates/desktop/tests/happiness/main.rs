#[allow(dead_code)]
#[path = "../first_cities/measure.rs"]
mod measure;
#[allow(dead_code)]
#[path = "../first_cities/table.rs"]
mod table;
#[allow(dead_code)]
#[path = "../first_cities/window.rs"]
mod window;

use std::path::Path;
use std::time::Duration;

use desktop::Selection;
use eframe::egui::{Key, Vec2, vec2};
use measure::{Pair, lettering, measure, open_both_under};
use serde_json::{Value, json};
use session::Session;
use sim::{ActorId, CityId, Hex, Order};
use table::{Hands, RULES, Table, fresh_folder, overlapping};
use window::{Gesture, LAPTOP, MONITOR, Stage};

const HUMAN: ActorId = ActorId(1);
const CAPITAL: CityId = CityId(1);
const SECOND: CityId = CityId(2);
const CENTER: Hex = Hex { column: 3, row: 4 };
const FAR: Hex = Hex { column: 11, row: 4 };
const PAINT_PAUSE: Duration = Duration::from_millis(100);
const SIZES: [Vec2; 2] = [vec2(1128.0, 752.0), vec2(1920.0, 1080.0)];

fn rules() -> String {
    let mut rules: Value = serde_json::from_str(RULES).unwrap();
    let entries = &mut rules["entries"];
    entries["unhappiness"] = json!({
        "source": {"happiness": {
            "rounds_between_censuses": 1, "smallest_city": 3,
            "percent_of_median": 80, "percent_per_city": 1,
            "happy_in_capital": 3, "happy_per_luxury": 1,
            "slowdown_per_point": 2, "most_slowdown": 80, "yield_loss": 10
        }},
        "effects": []
    });
    for (id, effect) in [
        (
            "counting_house",
            json!({"kind": {"stat": {"ease": "poverty"}}, "amount": {"flat": 2}}),
        ),
        (
            "song_hall",
            json!({"kind": {"stat": "happiness"}, "amount": {"flat": 2}}),
        ),
        (
            "mint",
            json!({"kind": {"yield": "gold"}, "amount": {"flat": 10}}),
        ),
    ] {
        entries[id] = json!({"source": {"building": {"cost": 20}}, "effects": [effect]});
    }
    entries["archive"] = json!({
        "source": {"building": {"cost": 20, "upkeep": 2}},
        "effects": [{"kind": {"yield": "food"}, "amount": {"flat": 1}}]
    });
    rules.to_string()
}

fn hex(column: u16, row: u16) -> Hex {
    Hex { column, row }
}

fn uneasy() -> Session {
    uneasy_with(&[])
}

fn uneasy_with(second_city: &[&str]) -> Session {
    let world = json!({
        "map": {"columns": 24, "rows": 9, "tiles": []},
        "city_center": {"food": 20, "gold": 8, "production": 10, "science": 8, "culture": 8},
        "buildings": [],
        "settler": {"id": 1, "at": hex(0, 0)},
        "rivals": [{"actor": 2, "computer": false}],
        "cities": [
            {"owner": 1, "at": CENTER, "population": 8},
            {"owner": 1, "at": FAR, "population": 7, "buildings": second_city},
            {"owner": 2, "at": hex(17, 4), "population": 7, "buildings": ["mint"]},
            {"owner": 2, "at": hex(20, 0), "population": 7, "buildings": ["mint"]},
            {"owner": 2, "at": hex(22, 4), "population": 7, "buildings": ["mint"]}
        ],
        "units": []
    });
    let mut game = Session::new(serde_json::from_value(world).unwrap(), &rules()).unwrap();
    for (city, product) in [(1, "workshop"), (2, "storehouse")] {
        let queue = vec![product.to_owned()];
        let city = CityId(city);
        game.play(HUMAN, &Order::SetProduction { city, queue })
            .unwrap();
    }
    game
}

fn opened(name: &str, size: Vec2) -> Table {
    let mut table = Table::open_under(&rules(), fresh_folder(name), size);
    table.start(uneasy());
    table
}

fn end_round(table: &mut Table) {
    table.end_turn(Hands::Keyboard);
    if table.session().world().map().actor != HUMAN {
        table.end_turn(Hands::Keyboard);
    }
}

fn shows(table: &Table, wanted: &[&str]) {
    let texts: Vec<_> = table.texts().into_iter().map(|(text, _)| text).collect();
    let mut lines = texts.windows(wanted.len());
    assert!(
        lines.any(|lines| lines == wanted),
        "{wanted:?} in {texts:?}"
    );
}

#[test]
fn the_score_opens_into_its_sum_its_costs_and_what_citizens_expect() {
    for (index, size) in SIZES.into_iter().enumerate() {
        let mut table = opened(&format!("score-{index}"), size);
        table.push("Empire happiness");
        shows(&table, &["Happiness 75 of 100"]);
        shows(&table, &["Unhappy citizens", "2"]);
        assert!(table.reads("Growth and settlers slow below 50."));
        assert!(table.reads("Citizens expect nothing until the census of round 1."));
        table.key(Key::Escape);

        end_round(&mut table);
        let alert =
            "Happiness is 13. Growth and settlers 74% slower. 10% less of all yields but food.";
        assert!(table.has_button(alert), "{:?}", table.buttons());
        table.push("Empire happiness");
        shows(&table, &["Happiness 13 of 100"]);
        shows(&table, &["Happy citizens", "3", "Unhappy citizens", "11"]);
        shows(
            &table,
            &[
                "Growth and settlers 74% slower.",
                "10% less of all yields but food.",
            ],
        );
        shows(&table, &["Gold", "2.08", "Science", "0.92"]);
        assert!(table.reads("81% of the middle city in the census of round 2."));
        assert_eq!(overlapping(&table.painted()), None);

        table.push("Oxyrynchus  0 happy, 6 unhappy");
        assert_eq!(table.app().selection(), Selection::City(SECOND));
        assert!(table.reads("Nothing makes citizens happy here yet."));
        assert_eq!(overlapping(&table.painted()), None);
    }
}

#[test]
fn a_city_names_a_cause_and_a_remedy_for_every_unhappy_citizen() {
    let mut table = opened("causes", SIZES[0]);
    end_round(&mut table);
    table.select(Hands::Keyboard, FAR, Selection::City(SECOND));
    assert!(!table.reads("Poverty"));
    table.push("City happiness");
    shows(
        &table,
        &[
            "Isolation 2: not connected to the capital",
            "Connect it to Memphis.",
            "Poverty 4: 8 of 14.56 gold",
            "Build Mint, or research Weights for Weigh house.",
            "Needs count yields before the 10% loss.",
        ],
    );
    let counting_house = table.described("Add Counting house");
    assert!(counting_house.ends_with("−2 unhappy"), "{counting_house}");
    assert!(table.described("Add Mint").ends_with("−4 unhappy"));

    table.select(Hands::Keyboard, CENTER, Selection::City(CAPITAL));
    shows(&table, &["Happy: 3 from capital."]);
    let song_hall = table.described("Add Song hall");
    assert!(song_hall.ends_with("no change yet"), "{song_hall}");
}

#[test]
fn moving_a_citizen_shows_a_settler_sooner_when_it_lifts_the_score() {
    let market = hex(4, 4);
    let around = [hex(2, 4), hex(2, 3), hex(3, 3), hex(2, 5), hex(3, 5)];
    let mut tiles: Vec<_> = around
        .map(|at| json!({"at": at, "yields": {"food": 9}}))
        .into();
    tiles.push(json!({"at": market, "yields": {"gold": 8}}));
    let world = json!({
        "map": {"columns": 24, "rows": 9, "tiles": tiles},
        "city_center": {"food": 8, "gold": 8, "production": 10, "science": 8, "culture": 8},
        "buildings": [],
        "settler": {"id": 1, "at": hex(0, 0)},
        "rivals": [{"actor": 2, "computer": false}],
        "cities": [
            {"owner": 1, "at": CENTER, "population": 5},
            {"owner": 2, "at": hex(12, 4), "population": 4, "buildings": ["mint"]},
            {"owner": 2, "at": hex(20, 4), "population": 4, "buildings": ["mint"]}
        ],
        "units": []
    });
    let mut rules: Value = serde_json::from_str(&rules()).unwrap();
    rules["entries"]["unhappiness"]["source"]["happiness"]["yield_loss"] = json!(0);
    let rules = rules.to_string();
    let mut game = Session::new(serde_json::from_value(world).unwrap(), &rules).unwrap();
    let order = Order::SetProduction {
        city: CAPITAL,
        queue: vec!["settler".into()],
    };
    game.play(HUMAN, &order).unwrap();
    let mut table = Table::open_under(&rules, fresh_folder("sooner"), SIZES[0]);
    table.start(game);
    end_round(&mut table);
    table.select(Hands::Keyboard, CENTER, Selection::City(CAPITAL));
    table.point(Hands::Keyboard, market);
    let texts: Vec<_> = table.texts().into_iter().map(|(text, _)| text).collect();
    let change = texts
        .iter()
        .find(|text| text.contains("Settler: ") && text.contains("was"));
    let change = change.unwrap_or_else(|| panic!("{texts:?}"));
    assert!(!change.contains("production"), "{change}");
    assert!(
        change.ends_with("Settler: 3 turns, was 5 turns."),
        "{change}"
    );
}

#[test]
fn a_poor_city_says_that_its_needs_leave_upkeep_out() {
    let mut table = Table::open_under(&rules(), fresh_folder("upkeep"), SIZES[0]);
    table.start(uneasy_with(&["archive"]));
    end_round(&mut table);
    table.select(Hands::Keyboard, FAR, Selection::City(SECOND));
    table.push("City happiness");
    shows(&table, &["Poverty 4: 8 of 14.56 gold"]);
    shows(
        &table,
        &["Needs count yields before upkeep and the 10% loss."],
    );
}

#[test]
fn the_ledgers_show_what_unhappiness_takes() {
    let mut table = opened("ledgers", SIZES[0]);
    end_round(&mut table);
    table.select(Hands::Keyboard, CENTER, Selection::City(CAPITAL));
    table.push("City food");
    shows(
        &table,
        &[
            "Each turn",
            "+20",
            "Eaten by citizens",
            "−16",
            "Unhappiness",
            "−2.96",
            "Surplus",
            "+1.04",
        ],
    );
    table.push("City gold");
    shows(&table, &["Unhappiness", "−10%", "Each turn", "+7.20"]);
}

fn measure_reasons(stage: &Stage, table: &mut Table, name: &str) {
    let corner = table.harness.ctx.content_rect().max;
    table.gesture(Gesture::Point(corner - vec2(314.0, 7.0)));
    table.settle();
    std::thread::sleep(PAINT_PAUSE);
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("captures");
    stage.keep_capture(&folder.join(format!("{name}.png")));
    let capture = stage.capture();
    let first = table.button("City happiness");
    let mut reasons = table.texts();
    let work = reasons
        .iter()
        .find(|(text, _)| text.starts_with("Storehouse:"));
    let end = work.unwrap().1.top();
    reasons.retain(|(_, rect)| {
        rect.left() >= first.left() - 30.0 && rect.top() >= first.top() && rect.top() < end
    });
    assert_eq!(reasons.len(), 8, "{reasons:?}");
    for (text, rect) in reasons {
        let found = lettering(&capture, rect);
        assert!(found.contrast >= 4.5, "{name}: {text} {}", found.contrast);
        assert!(found.ink.height() >= 9.0, "{name}: {text}");
    }
}

#[test]
#[ignore = "needs a graphics device and the window-check shell"]
fn happiness_is_legible_in_real_windows() {
    for (name, screen) in [("laptop", LAPTOP), ("monitor", MONITOR)] {
        let prepared = uneasy();
        let title = format!("happiness-{name}");
        let Pair {
            mut stage,
            mut table,
            ..
        } = open_both_under(&rules(), &title, &prepared, screen);
        end_round(&mut table);
        table.push("Empire happiness");
        measure(&stage, &mut table, &format!("{title}-empire"));
        table.key(Key::Escape);
        table.select(Hands::Keyboard, FAR, Selection::City(SECOND));
        table.push("City happiness");
        measure_reasons(&stage, &mut table, &format!("{title}-city"));
        assert!(stage.close_game(), "the game closed cleanly");
    }
}
