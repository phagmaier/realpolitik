#[allow(dead_code)]
#[path = "../first_cities/measure.rs"]
mod measure;
#[allow(dead_code)]
#[path = "../first_cities/table.rs"]
mod table;
#[allow(dead_code)]
#[path = "../first_cities/window.rs"]
mod window;

use std::fs;

use desktop::{Command, Selection};
use eframe::egui::{Key, Modifiers, Pos2, Rect, Shape, Vec2, vec2};
use serde_json::{Value, json};
use session::Session;
use sim::{ActorId, CityId, Hex, Order, UnitId};
use table::{Hands, Table, fresh_folder, overlapping, settings_beside};

const RULES: &str = include_str!("../../../../content/rules.json");
const LAPTOP: Vec2 = vec2(1128.0, 752.0);
const FRAME: f32 = 1.0 / 60.0;
const HUMAN: ActorId = ActorId(1);
const RIVAL: ActorId = ActorId(2);
const CAPITAL: Hex = Hex { column: 4, row: 3 };
const CLAIM: Hex = Hex { column: 2, row: 3 };
const PURCHASE: Hex = Hex { column: 6, row: 3 };
const FARM: Hex = Hex { column: 3, row: 3 };
const FOUND: Order = Order::FoundCity { settler: UnitId(1) };

fn game(definition: Value) -> Session {
    Session::new(serde_json::from_value(definition).unwrap(), RULES).unwrap()
}

fn developed() -> Session {
    let mut session = game(json!({
        "map": {"columns": 12, "rows": 8, "tiles": [{"at": CLAIM, "yields": {"food": 2}}]},
        "city_center": {"food": 14, "production": 16, "gold": 20, "culture": 4, "science": 12},
        "buildings": [], "settler": {"id": 1, "at": CAPITAL},
        "units": [{"owner": 1, "id": 2, "kind": "worker", "at": FARM}]
    }));
    for order in [
        FOUND,
        Order::SetProduction {
            city: CityId(1),
            queue: vec!["storehouse".into()],
        },
        Order::SetResearch {
            queue: vec!["furrows".into()],
        },
    ] {
        session.play(HUMAN, &order).unwrap();
    }
    session
}

fn load(name: &str, session: &Session, speed: &str) -> Table {
    let folder = fresh_folder(name);
    fs::create_dir_all(&folder).unwrap();
    session.save(&folder.join("quicksave.json")).unwrap();
    let settings = json!({"motion": speed, "move_on": false});
    fs::write(settings_beside(&folder), settings.to_string()).unwrap();
    let mut table = Table::open_at_pace(folder, LAPTOP, FRAME);
    table.key(Key::F9);
    table
}

fn visit(table: &mut Table, label: &str, at: Hex) {
    table.push(label);
    assert_eq!(table.app().cursor(), at, "{label}");
    let place = table.app().projection();
    assert!(place.area.contains(place.center_of(at)), "{label}");
    table.key(Key::L);
    assert!(table.reads("Event log"));
}

fn entries(table: &Table) -> Vec<String> {
    let area = table.app().projection().area;
    let mut buttons = table.buttons();
    buttons.retain(|(_, rect)| area.contains(rect.center()));
    buttons.sort_by(|a, b| a.1.top().total_cmp(&b.1.top()));
    buttons.into_iter().map(|(name, _)| name).collect()
}

fn hex_outlines(table: &Table, hex: Hex) -> Vec<f32> {
    let place = table.app().projection();
    let mut radii: Vec<_> = table
        .shapes()
        .into_iter()
        .filter_map(|(shape, _)| {
            let Shape::Path(path) = shape else {
                return None;
            };
            let rect = Rect::from_points(&path.points);
            (path.closed
                && path.points.len() == 6
                && rect.center().distance(place.center_of(hex)) < 1.0)
                .then_some(rect.height() / 2.0)
        })
        .collect();
    radii.sort_by(f32::total_cmp);
    radii
}

#[test]
fn founding_marks_its_hex_briefly_unless_motion_is_off() {
    for speed in ["normal", "off"] {
        let mut table = load(&format!("mark-{speed}"), &walker(), speed);
        table.key(Key::Space);
        table.key(Key::F);
        let first = hex_outlines(&table, CAPITAL);
        table.harness.run_steps(6);
        let later = hex_outlines(&table, CAPITAL);
        table.harness.run_steps(60);
        let settled = hex_outlines(&table, CAPITAL);
        if speed == "off" {
            assert_eq!(first, settled);
        } else {
            assert_ne!(first, later);
            assert!(first.iter().any(|radius| !settled.contains(radius)));
            assert!(settled.iter().all(|radius| first.contains(radius)));
        }
        assert!(table.has_button("Founded Memphis"));
    }
}

#[test]
fn the_same_rounds_survive_a_save_with_or_without_motion() {
    let mut logs = Vec::new();
    for speed in ["normal", "short", "off"] {
        let mut table = load(&format!("notices-{speed}"), &developed(), speed);
        table.point(Hands::Keyboard, PURCHASE);
        table.end_turn(Hands::Keyboard);
        assert_eq!(table.app().cursor(), PURCHASE);
        assert_eq!(table.app().selection(), Selection::Nothing);
        assert!(table.has_button("Discovered Furrows. Unlocked Farm"));
        table.give(
            Hands::Keyboard,
            &Order::BuyTile {
                city: CityId(1),
                tile: PURCHASE,
            },
        );
        table.key(Key::Escape);
        table.select(Hands::Keyboard, FARM, Selection::Unit(UnitId(2)));
        table.key(Key::I);
        for _ in 0..2 {
            table.end_turn(Hands::Keyboard);
        }
        table.push("Log");
        let before = entries(&table);
        assert_eq!(overlapping(&table.painted()), None);
        assert!(table.smallest_text() >= 13.0);
        table.key(Key::F5);
        let saved = Session::load(&table.folder.join("quicksave.json"), RULES).unwrap();
        assert_eq!(saved.notices(), table.desk.session().notices());
        saved.replay(RULES).unwrap();
        table.end_turn(Hands::Keyboard);
        table.key(Key::F9);
        table.key(Key::L);
        assert_eq!(entries(&table), before);
        assert!(!table.reads("Round 5 began"));
        for (label, at) in [
            ("Round 4 began", CAPITAL),
            ("Farm finished", FARM),
            ("Memphis bought land for 16 gold", PURCHASE),
            ("Memphis claimed new land", CLAIM),
            ("Memphis grew to 2 citizens", CAPITAL),
            ("Memphis finished Storehouse", CAPITAL),
            ("Discovered Furrows. Unlocked Farm", CAPITAL),
            ("Founded Memphis", CAPITAL),
            ("Round 1 began", CAPITAL),
        ] {
            visit(&mut table, label, at);
        }
        logs.push(before);
    }
    assert!(logs.windows(2).all(|pair| pair[0] == pair[1]));
}

fn at(column: u16) -> Hex {
    Hex { column, row: 0 }
}

fn passing(unit: &str, start: u16) -> Session {
    let mut session = game(json!({
        "map": {"columns": 12, "rows": 1, "tiles": []},
        "city_center": {}, "buildings": [], "settler": {"id": 1, "at": at(0)},
        "rivals": [{"actor": 2}],
        "units": [{"owner": 2, "id": 1, "kind": unit, "at": at(start)}]
    }));
    session.play(HUMAN, &Order::EndTurn).unwrap();
    session
}

#[test]
fn first_contact_links_to_the_seen_step_not_the_hidden_destination() {
    for (seen, path) in [
        (true, vec![at(2), at(1), at(2), at(3)]),
        (false, vec![at(4), at(5)]),
    ] {
        let mut session = passing("scout", 3);
        let movement = Order::Move {
            unit: UnitId(1),
            path,
        };
        let moved = session.play(RIVAL, &movement).unwrap();
        for segment in moved.travel {
            assert!(segment.path.iter().all(|hex| *hex == at(1)));
        }
        session.play(RIVAL, &Order::EndTurn).unwrap();
        assert!(session.world().map().contacts.is_empty());
        let mut table = load("notices-contact", &session, "normal");
        table.key(Key::L);
        let log = entries(&table);
        if seen {
            visit(&mut table, "Met Phoenicia: scout", at(1));
            assert_eq!(log.len(), 3, "{log:?}");
        } else {
            assert_eq!(log, ["Round 2 began", "Round 1 began"]);
        }
    }
}

#[test]
fn a_meeting_keeps_what_was_seen_even_after_losing_sight_and_reloading() {
    let session = game(json!({
        "map": {"columns": 12, "rows": 1, "tiles": []},
        "city_center": {}, "buildings": [], "settler": {"id": 1, "at": at(1)},
        "rivals": [{"actor": 2}],
        "units": [{"owner": 2, "id": 1, "kind": "scout", "at": at(2)}]
    }));
    let mut table = load("met-scout", &session, "off");
    table.key(Key::L);
    let before = entries(&table);
    visit(&mut table, "Met Phoenicia: scout", at(2));
    table.key(Key::L);
    table.select(Hands::Keyboard, at(1), Selection::Unit(UnitId(1)));
    table.key(Key::ArrowLeft);
    table.key(Key::M);
    assert!(table.app().view().observation.map.contacts.is_empty());
    table.key(Key::F5);
    table.key(Key::F9);
    table.key(Key::L);
    assert_eq!(entries(&table), before);
}

#[test]
fn a_foreign_city_in_sight_has_a_name_but_no_private_accounts() {
    let mut session = passing("settler", 1);
    session.play(RIVAL, &FOUND).unwrap();
    session.play(RIVAL, &Order::EndTurn).unwrap();
    let mut table = load("notices-city", &session, "normal");
    table.key(Key::L);
    visit(&mut table, "Found Tyre, a city of Phoenicia", at(1));
    assert_eq!(entries(&table).len(), 4);
}

#[test]
fn the_log_keeps_the_birthplace_of_a_worker_who_has_moved_on() {
    let mut session = developed();
    let worker = Order::SetProduction {
        city: CityId(1),
        queue: vec!["worker".into()],
    };
    session.play(HUMAN, &worker).unwrap();
    for _ in 0..2 {
        session.play(HUMAN, &Order::EndTurn).unwrap();
    }
    let worker = session
        .world()
        .map()
        .units
        .iter()
        .find(|unit| unit.at == CAPITAL)
        .unwrap()
        .id;
    let away = Hex {
        column: 5,
        ..CAPITAL
    };
    session
        .play(
            HUMAN,
            &Order::Move {
                unit: worker,
                path: vec![away],
            },
        )
        .unwrap();
    let mut table = load("notices-birthplace", &session, "normal");
    table.point(Hands::Keyboard, away);
    table.key(Key::L);
    visit(&mut table, "Worker ready for orders", CAPITAL);
}

fn walker() -> Session {
    game(json!({
        "map": {"columns": 14, "rows": 8, "tiles": []},
        "city_center": {}, "buildings": [], "settler": {"id": 1, "at": CAPITAL}
    }))
}

fn token(table: &Table) -> Pos2 {
    let place = table.app().projection();
    table
        .shapes()
        .into_iter()
        .find_map(|(shape, _)| match shape {
            Shape::Circle(circle)
                if circle.radius > place.radius * 0.25 && circle.fill.a() != 0 =>
            {
                Some(circle.center)
            }
            _ => None,
        })
        .unwrap()
}

#[test]
fn motion_follows_the_route_but_a_second_order_acts_at_once() {
    let mut durations = Vec::new();
    for speed in ["normal", "short", "off"] {
        let mut table = load(&format!("moving-{speed}"), &walker(), speed);
        table.key(Key::Space);
        let from = token(&table);
        table.key(Key::ArrowRight);
        table.key(Key::ArrowRight);
        let order = table.key(Key::M);
        let [Command::Play(Order::Move { path, .. })] = order.as_slice() else {
            panic!("{order:?}")
        };
        let place = table.app().projection();
        let offset = from - place.center_of(CAPITAL);
        let [step, end] = path.as_slice() else {
            panic!("{path:?}")
        };
        let step = place.center_of(*step) + offset;
        let end = place.center_of(*end) + offset;
        let mut route = Vec::new();
        while token(&table).distance(end) > 1.0 {
            route.push(token(&table));
            assert!(route.len() < 60);
            table.harness.step();
        }
        if speed == "off" {
            assert!(route.is_empty());
        } else {
            assert!(route.iter().any(|p| p.distance(step) < place.radius * 0.32));
        }
        durations.push(route.len());
    }
    assert!(durations[0] > durations[1] && durations[1] > durations[2]);
    let mut table = load("moving-press", &walker(), "normal");
    table.key(Key::Space);
    table.key(Key::ArrowRight);
    table.key(Key::ArrowRight);
    table.key(Key::M);
    assert!(token(&table).distance(table.app().projection().center_of(PURCHASE)) > 50.0);
    assert_eq!(table.key(Key::F), [Command::Play(FOUND)]);
    assert_eq!(table.app().view().city(CityId(1)).unwrap().at, PURCHASE);
    assert!(table.has_button("Founded Memphis"));
}

#[test]
fn clicking_a_moving_token_selects_that_unit_at_its_destination() {
    let mut table = load("moving-click", &walker(), "normal");
    table.key(Key::Space);
    table.key(Key::ArrowRight);
    table.key(Key::ArrowRight);
    table.key(Key::M);
    table.harness.run_steps(8);
    let at = token(&table);
    let place = table.app().projection();
    assert!(at.distance(place.center_of(PURCHASE)) > place.radius);
    table.click(at);
    assert_eq!(table.app().selection(), Selection::Unit(UnitId(1)));
    assert_eq!(table.app().cursor(), PURCHASE);
    assert_eq!(table.key(Key::F), [Command::Play(FOUND)]);
}

#[test]
fn choosing_the_current_speed_preserves_unreadable_settings() {
    let folder = fresh_folder("bad-motion");
    fs::create_dir_all(&folder).unwrap();
    let path = settings_beside(&folder);
    fs::write(&path, b"unreadable").unwrap();
    let mut table = Table::open(folder, LAPTOP);
    table.key(Key::F2);
    table.push("Normal");
    assert_eq!(fs::read(path).unwrap(), b"unreadable");
}

#[test]
fn motion_can_be_shortened_or_stopped_and_never_changes_the_campaign() {
    let folder = fresh_folder("motion-setting");
    let mut table = Table::open(folder.clone(), LAPTOP);
    table.key(Key::F5);
    let saved = || fs::read(folder.join("quicksave.json")).unwrap();
    let before = saved();
    table.key(Key::F2);
    table.tab_to("Short");
    table.key(Key::Space);
    let stored =
        || serde_json::from_slice::<Value>(&fs::read(settings_beside(&folder)).unwrap()).unwrap();
    assert_eq!(stored()["motion"], "short");
    table.push("Off");
    assert_eq!(stored()["motion"], "off");
    table.key(Key::F5);
    assert!(saved() == before);
    let mut again = Table::open_at_pace(folder, LAPTOP, FRAME);
    again.key(Key::F2);
    assert!(again.reads("Units move instantly"));
    again.push("Normal");
    assert!(!again.reads("Units move instantly"));
}

#[test]
fn the_log_remains_readable_during_the_wait_and_older_rounds_stay_reachable() {
    let mut table = load("notices-wait", &walker(), "normal");
    for _ in 0..11 {
        table.end_turn(Hands::Keyboard);
    }
    table
        .harness
        .key_press_modifiers(Modifiers::SHIFT, Key::Enter);
    table.draw();
    table.harness.key_press(Key::L);
    table.draw();
    assert!(table.app().is_waiting());
    assert!(table.has_button("Round 12 began"));
    table.push("Earlier rounds");
    visit(&mut table, "Round 1 began", CAPITAL);
    assert!(table.has_button("Round 13 began"));
}

#[test]
#[ignore = "needs a graphics device and the window-check shell"]
fn real_window() {
    for screen in [window::LAPTOP, window::MONITOR] {
        let name = format!("notices-{}", screen.scale);
        let measure::Pair {
            stage, mut table, ..
        } = measure::open_both(&name, Some(&developed()), screen);
        table.key(Key::F9);
        std::thread::sleep(std::time::Duration::from_millis(100));
        table.end_turn(Hands::Keyboard);
        let expected = fs::read(table.folder.join("autosave 1.json")).unwrap();
        window::wait_for("the same second round in the window", || {
            (fs::read(stage.saves().join("autosave 1.json")).ok()? == expected).then_some(())
        });
        table.key(Key::L);
        measure::measure(&stage, &mut table, &format!("{name}-log"));
        table.key(Key::F2);
        measure::measure(&stage, &mut table, &format!("{name}-settings"));
        table.key(Key::F1);
        measure::measure(&stage, &mut table, &format!("{name}-guide"));
    }
}
