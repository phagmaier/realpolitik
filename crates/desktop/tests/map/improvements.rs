use std::fs;

use desktop::{Command, Selection};
use eframe::egui::{Key, Pos2, Rect, Shape, vec2};
use serde_json::{Value, json};
use session::Session;
use sim::{Hex, Improvement, Order, UnitId};

use crate::measure::{Pair, measure, open_both_under};
use crate::real_window::gray;
use crate::table::{Hands, RULES, Table, fresh_folder};
use crate::window::{Capture, LAPTOP as LAPTOP_SCREEN};
use crate::{LAPTOP, SMALLEST_TEXT};

const ADDED: &str = "orchard_terrace";
const WORKER: UnitId = UnitId(2);
const WORKED: Hex = hex(4, 3);
const FARM: Hex = hex(2, 1);
const MINE: Hex = hex(3, 1);
const SECOND_MINE: Hex = hex(5, 1);
const TERRACE: Hex = hex(4, 1);
const DARK: f32 = 120.0;
const DISC: f32 = 0.18 * 1.35;
const CLEARLY_DIFFERENT: f32 = 0.15;

const fn hex(column: u16, row: u16) -> Hex {
    Hex { column, row }
}

fn rules_with(names: &[&str]) -> String {
    let mut rules: Value = serde_json::from_str(RULES).unwrap();
    for name in names {
        rules["entries"][*name] = json!({
            "source": {"improvement": {"terrain": "hill", "rounds": 3}},
            "effects": [{"kind": {"yield": "food"}, "amount": {"flat": 2}}]
        });
        rules["entries"][format!("{name}_craft")] = json!({
            "source": {"technology": {"era": "ancient", "cost": 10, "prerequisites": []}},
            "effects": [
                {"kind": {"unlock": name}, "amount": {"flat": 1}},
                {
                    "kind": {"yield": "gold"}, "amount": {"flat": 1},
                    "per": {"worked_improvement": name}
                }
            ]
        });
    }
    rules.to_string()
}

fn hillside(rules: &str, road: Option<&str>) -> Session {
    let tiles = (0..9 * 5).map(|index| {
        let at = hex(index % 9, index / 9);
        let improvement = match at {
            FARM => Some("farm"),
            MINE | SECOND_MINE => Some("mine"),
            TERRACE => Some(ADDED),
            _ => None,
        };
        json!({
            "at": at, "terrain": "hill", "yields": {"production": 1},
            "improvement": improvement,
            "road": road.filter(|_| at == WORKED)
        })
    });
    let world = json!({
        "map": {"columns": 9, "rows": 5, "tiles": tiles.collect::<Vec<_>>()},
        "city_center": {"food": 3, "production": 2}, "buildings": [],
        "sources": ["stone_cutting", format!("{ADDED}_craft")],
        "settler": {"id": 1, "at": hex(4, 2)},
        "units": [{"owner": 1, "id": WORKER, "kind": "worker", "at": WORKED}]
    });
    let mut game = Session::new(serde_json::from_value(world).unwrap(), rules).unwrap();
    let settler = UnitId(1);
    let found = Order::FoundCity { settler };
    game.play(crate::HUMAN, &found).unwrap();
    game
}

fn opened(name: &str, rules: &str) -> Table {
    opened_with(name, rules, None)
}

fn opened_with(name: &str, rules: &str, road: Option<&str>) -> Table {
    let folder = fresh_folder(name);
    fs::create_dir_all(&folder).unwrap();
    let game = hillside(rules, road);
    game.save(&folder.join("quicksave.json")).unwrap();
    let mut table = Table::open_under(rules, folder, LAPTOP);
    table.key(Key::F9);
    assert_eq!(table.app().view().observation, game.world().observe());
    table
}

pub(crate) fn disc_on(table: &Table, at: Hex) -> Rect {
    let place = table.app().projection();
    let center = place.center_of(at);
    let discs = table.shapes().into_iter().filter_map(|(shape, _)| {
        let Shape::Circle(circle) = shape else {
            return None;
        };
        let fits = (circle.radius - place.radius * DISC).abs() < 0.01;
        (fits && circle.center.distance(center) < place.radius)
            .then(|| Rect::from_center_size(circle.center, vec2(2.0, 2.0) * circle.radius))
    });
    let discs: Vec<_> = discs.collect();
    assert_eq!(discs.len(), 1, "one improvement disc on {at}");
    discs[0]
}

pub(crate) fn symbol_on(table: &Table, at: Hex) -> Vec<Vec<[i32; 2]>> {
    let disc = disc_on(table, at);
    let paths = table.shapes().into_iter().filter_map(|(shape, _)| {
        let Shape::Path(path) = shape else {
            return None;
        };
        let inside = path.points.iter().all(|&point| disc.contains(point));
        let away = |point: Pos2| ((point - disc.center()) * 10.0).round();
        let points = path.points.iter().map(|&point| away(point));
        inside.then(|| points.map(|at| [at.x as i32, at.y as i32]).collect())
    });
    paths.collect()
}

#[test]
fn an_improvement_without_a_drawing_of_its_own_gets_the_default_symbol() {
    let table = opened("default-symbol", &rules_with(&[ADDED]));
    let [farm, mine, second_mine, added] =
        [FARM, MINE, SECOND_MINE, TERRACE].map(|at| symbol_on(&table, at));
    assert_eq!(mine, second_mine);
    assert!(!added.is_empty());
    assert_ne!(added, farm);
    assert_ne!(added, mine);
}

#[test]
fn each_build_button_orders_the_improvement_it_names() {
    let added = "Build an orchard terrace in 3 turns";
    let mine = "Build a mine in 3 turns";
    for (name, hands) in [("pointer", Hands::Pointer), ("keyboard", Hands::Keyboard)] {
        let rules = rules_with(&[ADDED]);
        let mut table = opened(&format!("build-{name}"), &rules);
        table.select(hands, WORKED, Selection::Unit(WORKER));
        assert!(table.has_button(mine));
        let given = match hands {
            Hands::Pointer => table.push(added),
            Hands::Keyboard => {
                table.tab_to(added);
                table.key(Key::Enter)
            }
        };
        let built = |id| {
            Command::Play(Order::Improve {
                worker: WORKER,
                improvement: Improvement::named(id),
            })
        };
        assert_eq!(given, [built(ADDED)]);
        table.select(hands, WORKED, Selection::Unit(WORKER));
        assert!(table.reads("Building an orchard terrace: 3 turns left"));

        let mut table = opened(&format!("shortcut-{name}"), &rules);
        table.select(hands, WORKED, Selection::Unit(WORKER));
        assert_eq!(table.key(Key::I), [built("mine")]);
    }
}

#[test]
fn an_added_improvement_is_named_wherever_it_shows() {
    let mut table = opened("added-words", &rules_with(&[ADDED]));
    table.point(Hands::Keyboard, TERRACE);
    assert!(table.reads("Hill with an orchard terrace"));
    table.select(Hands::Keyboard, WORKED, Selection::Unit(WORKER));
    table.push("Build an orchard terrace in 3 turns");
    for _ in 0..3 {
        table.end_turn(Hands::Keyboard);
    }
    assert!(table.has_button("Orchard terrace finished"));
    table.key(Key::F5);
    table.key(Key::F9);
    table.key(Key::L);
    assert!(table.has_button("Orchard terrace finished"));
}

#[test]
fn the_guide_shows_every_improvement_inside_the_window() {
    let names = [
        ADDED,
        "charcoal_burners_camp",
        "managed_coppice_woodland",
        "salt_evaporation_ponds",
        "stone_quarry_and_yard",
    ];
    let mut table = opened("guide-improvements", &rules_with(&names));
    table.key(Key::F1);
    let window = table.harness.ctx.content_rect();
    let texts = table.texts();
    for name in ["farm", "mine"].into_iter().chain(names) {
        let name = crate::table::title(name);
        let shown = texts.iter().filter(|(text, _)| *text == name);
        let shown: Vec<_> = shown.map(|(_, rect)| *rect).collect();
        assert_eq!(shown.len(), 1, "{name}: {shown:?}");
        assert!(window.contains_rect(shown[0]), "{name} at {}", shown[0]);
        assert!(shown[0].height() >= SMALLEST_TEXT);
    }
}

pub(crate) fn darkness(capture: &Capture, disc: Rect) -> Vec<bool> {
    const STEPS: usize = 24;
    let reach = disc.width() / 2.0;
    let along = |step: usize| (step as f32 + 0.5) / STEPS as f32 * 2.0 - 1.0;
    let points = (0..STEPS * STEPS).map(|n| vec2(along(n % STEPS), along(n / STEPS)));
    points
        .filter(|point| point.length() < 1.0)
        .map(|point| gray(capture.at(disc.center() + point * reach)) < DARK)
        .collect()
}

#[test]
#[ignore = "needs a graphics device and the window-check shell"]
fn real_window_shows_a_default_symbol_unlike_the_others_in_gray() {
    let rules = rules_with(&[ADDED]);
    let game = hillside(&rules, None);
    let Pair {
        mut stage,
        mut table,
        ..
    } = open_both_under(&rules, "window-improvements", Some(&game), LAPTOP_SCREEN);
    table.key(Key::F9);
    table.select(Hands::Keyboard, WORKED, Selection::Unit(WORKER));
    measure(&stage, &mut table, "improvements-map");
    let capture = stage.capture();
    let paper = |at| gray(capture.at(disc_on(&table, at).center_top() + vec2(0.0, 2.0)));
    assert!(paper(TERRACE) > 200.0, "{}", paper(TERRACE));
    let marks = [FARM, MINE, SECOND_MINE, TERRACE].map(|at| {
        let mark = darkness(&capture, disc_on(&table, at));
        let share = mark.iter().filter(|&&dark| dark).count() as f32 / mark.len() as f32;
        println!("{at}: {:.0}% ink", share * 100.0);
        mark
    });
    let apart = |a: usize, b: usize| {
        let pairs = marks[a].iter().zip(&marks[b]);
        pairs.filter(|(a, b)| a != b).count() as f32 / marks[a].len() as f32
    };
    let [same, farm, mine] = [apart(1, 2), apart(3, 0), apart(3, 1)];
    println!(
        "two mines differ by {same:.2}, the default from a farm by {farm:.2}, from a mine by {mine:.2}"
    );
    assert!(same < CLEARLY_DIFFERENT / 2.0);
    assert!(farm > CLEARLY_DIFFERENT && mine > CLEARLY_DIFFERENT);
    table.key(Key::F1);
    measure(&stage, &mut table, "improvements-guide");
    assert!(stage.close_game(), "the game closed cleanly");
}

#[test]
fn a_worker_builds_and_repairs_a_road_with_its_own_button_or_key() {
    let road = Command::Play(Order::Improve {
        worker: WORKER,
        improvement: Improvement::named("road"),
    });
    for (name, condition, button) in [
        ("new", None, "Build a road in 2 turns"),
        ("damaged", Some("damaged"), "Repair the road in 2 turns"),
    ] {
        let mut table = opened_with(&format!("road-{name}"), &rules_with(&[ADDED]), condition);
        assert!(!table.reads("Damaged road"));
        table.point(Hands::Keyboard, WORKED);
        assert_eq!(table.reads("Damaged road"), condition.is_some());
        table.select(Hands::Pointer, WORKED, Selection::Unit(WORKER));
        assert_eq!(table.push(button), std::slice::from_ref(&road));
        table.select(Hands::Pointer, WORKED, Selection::Unit(WORKER));
        assert!(table.reads("Building a road: 2 turns left"));

        let mut table = opened_with(
            &format!("road-key-{name}"),
            &rules_with(&[ADDED]),
            condition,
        );
        table.select(Hands::Keyboard, WORKED, Selection::Unit(WORKER));
        assert_eq!(table.key(Key::R), std::slice::from_ref(&road));
    }
}
