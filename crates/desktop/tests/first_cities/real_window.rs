use std::fs;
use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::measure::{Pair, cursor_marks, lettering, measure, near, open_both, quicksave};
use crate::table::{Hands, Table, plan_turn};
use crate::window::{Capture, LAPTOP, Stage, patiently, wait_for};
use crate::{headless, played_to};
use desktop::Selection;
use eframe::egui::{Color32, Key, Modifiers, Rect, Vec2, vec2};
use rivals::Memory;
use session::Session;
use sim::{Hex, Order, UnitId};

const OWN: Color32 = Color32::from_rgb(0x1d, 0x4f, 0x91);
const HALFWAY: u32 = 38;
const LAST_ROUND: u32 = 60;
const REPLY_PAUSE: Duration = Duration::from_millis(70);
const NEW_ROUND: Duration = Duration::from_millis(200);
const MOVING_ON: Duration = Duration::from_millis(400);
const PRESS_IN_THE_WINDOW: Duration = Duration::from_millis(17);
const CHOICE: &str = "Move on to the next decision automatically";

fn measure_flag(capture: &Capture, table: &Table, hex: Hex) {
    let place = table.app().projection();
    let center = place.center_of(hex);
    let disc = Rect::from_center_size(center, Vec2::splat(place.radius * 0.4));
    let pixels: Vec<_> = capture.within(disc).collect();
    let blue = pixels.iter().filter(|(_, color)| near(*color, OWN, 24));
    let share = blue.count() as f32 / pixels.len() as f32;
    assert!((0.1..0.7).contains(&share), "flag at {hex}: {share} blue");
    let above = center - vec2(0.0, place.radius * 0.55);
    let label = lettering(capture, Rect::from_center_size(above, vec2(36.0, 15.0)));
    assert!(label.contrast >= 4.5, "turns at {hex}: {}", label.contrast);
    println!(
        "walk: flag {:.0}% blue, turns {} px tall, contrast {:.1}",
        share * 100.0,
        label.ink.height(),
        label.contrast
    );
}

fn measure_citizen(capture: &Capture, table: &Table, from: Hex, to: Hex) {
    let place = table.app().projection();
    let radius = place.radius * 0.24;
    let arm = radius * 0.6;
    for (hex, name, upright) in [(from, "−", false), (to, "+", true)] {
        let middle = place.center_of(hex) + vec2(0.0, place.radius * 0.12);
        let is = |away: Vec2, color| near(capture.at(middle + away), color, 24);
        let (left, right) = (vec2(-arm, 0.0), vec2(arm, 0.0));
        let (above, below) = (vec2(0.0, -arm), vec2(0.0, arm));
        assert!(is(left, Color32::WHITE) && is(right, Color32::WHITE));
        let stem = if upright { Color32::WHITE } else { OWN };
        assert!(is(above, stem) && is(below, stem), "{name} at {hex}");
        let corner = vec2(arm, arm);
        assert!(is(corner, OWN) && is(-corner, OWN), "{name} at {hex}");
        println!(
            "citizen: {name} at {hex}, {:.0} px wide",
            radius * 1.6 * capture.pixels_per_point
        );
    }
}

fn place_and_release(stage: &Stage, table: &mut Table) {
    let city = |table: &Table| table.app().view().observation.cities[0].clone();
    let before = city(table);
    let id = before.city;
    let after_locking = |tile: Hex| {
        let mut world = table.session().world().clone();
        world.apply(&Order::LockCitizen { city: id, tile }).unwrap();
        world.inspect_city(id).unwrap()
    };
    let mut idle = before.territory.iter().copied().filter(|tile| {
        let idle = *tile != before.at && !before.worked_tiles.contains(tile);
        idle && after_locking(*tile).food_surplus != before.food_surplus
    });
    let tile = idle.next().unwrap();
    let moved = |from: &[Hex], to: &[Hex]| {
        let mut left = from.iter().copied();
        left.find(|hex| !to.contains(hex)).unwrap()
    };
    let from = moved(&before.worked_tiles, &after_locking(tile).worked_tiles);
    let mark = |table: &mut Table, name: &str, from, to| {
        assert!(table.reads("Growth: "));
        measure(stage, table, name);
        measure_citizen(&stage.capture(), table, from, to);
    };
    table.point(Hands::Pointer, tile);
    mark(table, "work", from, tile);
    table.key(Key::W);
    sleep(REPLY_PAUSE);
    assert_eq!(city(table).locked_tiles, [tile]);
    mark(table, "release", tile, from);
    table.push("Release this citizen");
    sleep(REPLY_PAUSE);
    assert_eq!(city(table), before);
}

#[test]
#[ignore = "needs a graphics device and the window-check shell"]
fn the_early_rounds_in_a_real_window() {
    rounds_match("window-rounds-early", &headless(), HALFWAY);
}

#[test]
#[ignore = "needs a graphics device and the window-check shell"]
fn the_later_rounds_in_a_real_window() {
    rounds_match("window-rounds-late", &played_to(HALFWAY), LAST_ROUND);
}

fn rounds_match(name: &str, prepared: &Session, last_round: u32) {
    let Pair {
        mut stage,
        mut table,
        hands,
        folder,
    } = open_both(name, prepared, LAPTOP);
    table.key(Key::F11);
    wait_for("full screen", || stage.is_full_screen().then_some(()));
    println!("rounds: full screen on {}", stage.renderer());
    let mut memory = Memory::default();
    let round = |table: &Table| table.app().view().observation.round;
    let shadow = table.folder.join("autosave 1.json");
    let real = stage.saves().join("autosave 1.json");
    let started = Instant::now();
    let first_round = round(&table);
    let mut moved_on = 0;
    while round(&table) < last_round {
        let hands = if round(&table) % 2 == 1 {
            Hands::Pointer
        } else {
            Hands::Keyboard
        };
        plan_turn(&mut table, &mut memory, |table, order| {
            let start = table.presses;
            let answered = table.give(hands, order);
            assert!(!answered.is_empty(), "{order:?}");
            sleep(REPLY_PAUSE);
            if let Order::Move { unit, .. } | Order::Improve { worker: unit, .. } = *order
                && table.app().selection() != Selection::Unit(unit)
            {
                moved_on += 1;
                let presses = table.presses - start;
                sleep(MOVING_ON + PRESS_IN_THE_WINDOW * presses as u32);
            }
        });
        let expected = fs::read(&shadow).unwrap();
        let agreed = patiently(|| (fs::read(&real).ok()? == expected).then_some(()));
        if agreed.is_none() {
            let picture = folder.join("diverged.png");
            stage.keep_capture(&picture);
            panic!("round {} differs, see {}", round(&table), picture.display());
        }
        sleep(NEW_ROUND);
    }
    println!(
        "rounds: {first_round} to {last_round} with {} gestures in {:.0} s, moved on {moved_on} times, every autosave identical",
        hands.borrow().gestures,
        started.elapsed().as_secs_f32()
    );
    assert!(stage.close_game(), "the game closed cleanly");
}

#[test]
#[ignore = "needs a graphics device and the window-check shell"]
fn clicks_in_a_real_window_mark_the_right_hex() {
    let Pair {
        stage, mut table, ..
    } = open_both("window-picking", &headless(), LAPTOP);
    let place = table.app().projection();
    let size = table.app().view().observation.map.size;
    let home = table.app().cursor();
    let mut picked = 0;
    for hex in size.hexes_within(home, 2) {
        let center = place.center_of(hex);
        let corners = place.corners(hex);
        for side in 0..6 {
            let edge = corners[side].lerp(corners[(side + 1) % 6], 0.5);
            let at = center + (edge - center) * 0.93;
            table.click(at);
            assert_eq!(table.app().cursor(), hex);
            wait_for(&format!("a click at {at} to mark {hex}"), || {
                let capture = stage.capture();
                (cursor_marks(&capture, &table, hex) >= 5).then_some(())
            });
            picked += 1;
        }
    }
    println!("picking: {picked} clicks 7% inside a side marked the right hex");
}

#[test]
#[ignore = "needs a graphics device and the window-check shell"]
fn every_screen_is_readable_in_a_real_window() {
    let prepared = played_to(40);
    let Pair {
        mut stage,
        mut table,
        ..
    } = open_both("window-screens", &headless(), LAPTOP);
    send_the_scout_exploring(&stage, &mut table);
    quicksave(&prepared, [&table.folder, &stage.saves()]);
    table.key(Key::F9);
    assert_eq!(table.app().view().observation, prepared.world().observe());
    sleep(REPLY_PAUSE);
    tour(&stage, &mut table);
    table.key_with(Modifiers::SHIFT, Key::Enter);
    sleep(REPLY_PAUSE);
    table.key(Key::F5);
    assert!(stage.close_game(), "the game closed cleanly");
    let [expected, saved] = [table.folder.clone(), stage.saves()]
        .map(|folder| fs::read(folder.join("quicksave.json")).unwrap());
    assert!(expected == saved, "quitting lost the last save");
}

fn send_the_scout_exploring(stage: &Stage, table: &mut Table) {
    let scout = Selection::Unit(UnitId(3));
    let start = Hex { column: 4, row: 3 };
    table.select(Hands::Keyboard, start, scout);
    assert!(table.has_button("Explore"));
    measure(stage, table, "scout");
    table.key(Key::E);
    sleep(MOVING_ON);
    let at = table.app().view().unit(UnitId(3)).unwrap().at;
    assert_ne!(at, start);
    table.select(Hands::Keyboard, at, scout);
    assert!(table.has_button("Stop exploring"));
    wait_for("the window to mark the scout", || {
        (cursor_marks(&stage.capture(), table, at) >= 5).then_some(())
    });
    measure(stage, table, "exploring");
}

fn tour(stage: &Stage, table: &mut Table) {
    let capital = table.app().view().observation.cities[0].at;
    let city = sim::CityId(1);
    table.select(Hands::Pointer, capital, Selection::City(city));
    measure(stage, table, "city");
    place_and_release(stage, table);
    for (name, key) in [
        ("overview", Key::Escape),
        ("yields", Key::Y),
        ("technology", Key::T),
        ("games", Key::F10),
        ("settings", Key::F2),
        ("guide", Key::F1),
        ("guide-map", Key::F1),
    ] {
        table.key(key);
        measure(stage, table, name);
    }
    let kept = stage.saves().with_file_name("settings.json");
    assert!(!kept.exists());
    table.key(Key::F2);
    for expected in [r#"{"move_on":false}"#, r#"{"move_on":true}"#] {
        table.tab_to(CHOICE);
        table.key(Key::Space);
        wait_for("the settings file", || {
            (fs::read_to_string(&kept).ok()? == expected).then_some(())
        });
    }
    table.key(Key::Escape);
    table.key(Key::Escape);
    table.key(Key::Y);
    let units = &table.app().view().observation.map.units;
    let warrior = *units.iter().find(|unit| unit.id == UnitId(2)).unwrap();
    table.select(Hands::Keyboard, warrior.at, Selection::Unit(warrior.id));
    let far = Hex { column: 0, row: 6 };
    table.point(Hands::Keyboard, far);
    assert!(table.reads("The way is partly out of sight."));
    measure(stage, table, "route");
    table.key(Key::M);
    sleep(MOVING_ON);
    let next = table.app().cursor();
    assert_ne!(next, far, "the game moved on");
    wait_for("the window to move on", || {
        (cursor_marks(&stage.capture(), table, next) >= 5).then_some(())
    });
    measure(stage, table, "moved-on");
    let at = table.app().view().unit(warrior.id).unwrap().at;
    table.select(Hands::Keyboard, at, Selection::Unit(warrior.id));
    assert!(table.has_button("Stop walking"));
    table.point(Hands::Keyboard, far);
    let away = Hex { column: 3, ..far };
    table.point(Hands::Keyboard, away);
    wait_for("the window to mark the cursor", || {
        (cursor_marks(&stage.capture(), table, away) >= 4).then_some(())
    });
    measure(stage, table, "walk");
    measure_flag(&stage.capture(), table, far);
}
