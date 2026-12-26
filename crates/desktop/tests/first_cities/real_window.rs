use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::played_to;
use crate::table::{Hands, Table, fresh_folder, plan_turn};
use crate::window::{Capture, Gesture, PIXELS_PER_POINT, Stage, VirtualHands, patiently, wait_for};
use desktop::Selection;
use eframe::egui::{Color32, Key, Modifiers, Pos2, Rect, Vec2, vec2};
use rivals::Memory;
use session::Session;
use sim::{Hex, Order, UnitId};

const INK: Color32 = Color32::from_rgb(0x1c, 0x28, 0x33);
const OWN: Color32 = Color32::from_rgb(0x1d, 0x4f, 0x91);
const HALFWAY: u32 = 38;
const LAST_ROUND: u32 = 60;
const REPLY_PAUSE: Duration = Duration::from_millis(70);
const PAINT_PAUSE: Duration = Duration::from_millis(60);
const MOVING_ON: Duration = Duration::from_millis(400);
const PRESS_IN_THE_WINDOW: Duration = Duration::from_millis(17);
const CHOICE: &str = "Move on to the next decision automatically";

fn near(a: Color32, b: Color32, tolerance: u8) -> bool {
    (0..3).all(|channel| a[channel].abs_diff(b[channel]) <= tolerance)
}

fn cursor_marks(capture: &Capture, table: &Table, hex: Hex) -> usize {
    let place = table.app().projection();
    let center = place.center_of(hex);
    let corners = place.corners(hex);
    (0..6)
        .filter(|&side| {
            let edge = corners[side].lerp(corners[(side + 1) % 6], 0.5);
            let on_line = center + (edge - center) * 0.94;
            place.area.contains(on_line) && near(capture.at(on_line), INK, 40)
        })
        .count()
}

fn luminance(color: Color32) -> f32 {
    let linear = |channel: u8| {
        let share = f32::from(channel) / 255.0;
        if share <= 0.040_45 {
            share / 12.92
        } else {
            ((share + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(color.r()) + 0.7152 * linear(color.g()) + 0.0722 * linear(color.b())
}

fn contrast(a: Color32, b: Color32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

struct Lettering {
    ink: Rect,
    contrast: f32,
}

fn lettering(capture: &Capture, area: Rect) -> Lettering {
    let mut colors: BTreeMap<[u8; 4], usize> = BTreeMap::new();
    for (_, color) in capture.within(area) {
        *colors.entry(color.to_array()).or_default() += 1;
    }
    let (&[red, green, blue, _], _) = colors.iter().max_by_key(|&(_, count)| count).unwrap();
    let paper = Color32::from_rgb(red, green, blue);
    let mut ink = Rect::NOTHING;
    let mut strongest: f32 = 1.0;
    for (at, color) in capture.within(area.shrink(1.5)) {
        let contrast = contrast(color, paper);
        strongest = strongest.max(contrast);
        if contrast > 2.0 {
            ink.extend_with(at);
            ink.extend_with(at + vec2(1.0, 1.0));
        }
    }
    Lettering {
        ink,
        contrast: strongest,
    }
}

fn measure_labels(capture: &Capture, table: &Table, screen: &str) {
    let window = table.harness.ctx.content_rect();
    let (mut shortest, mut faintest, mut count) = (f32::INFINITY, f32::INFINITY, 0);
    for (name, rect) in table.texts() {
        assert!(window.contains_rect(rect), "{screen}: {name} at {rect}");
        let found = lettering(capture, rect);
        assert!(found.ink.is_positive(), "{screen}: {name} is not drawn");
        let edge = rect.shrink(0.5);
        let edge = Rect::from_min_max(
            (edge.min.to_vec2() * PIXELS_PER_POINT).to_pos2(),
            (edge.max.to_vec2() * PIXELS_PER_POINT).to_pos2(),
        );
        assert!(edge.contains_rect(found.ink), "{screen}: {name} is clipped");
        assert!(found.contrast >= 4.5, "{screen}: {name} {}", found.contrast);
        shortest = shortest.min(found.ink.height());
        faintest = faintest.min(found.contrast);
        count += 1;
    }
    println!(
        "{screen}: {count} texts inside the window, shortest {shortest} px, weakest contrast {faintest:.1}"
    );
}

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
            radius * 1.6 * PIXELS_PER_POINT
        );
    }
}

fn place_and_release(stage: &Stage, table: &mut Table) {
    let city = |table: &Table| table.app().view().observation.cities[0].clone();
    let before = city(table);
    let mut land = before.territory.iter().copied();
    let idle = |tile: &Hex| *tile != before.at && !before.worked_tiles.contains(tile);
    let tile = land.find(idle).unwrap();
    let moved = |from: &[Hex], to: &[Hex]| {
        let mut left = from.iter().copied();
        left.find(|hex| !to.contains(hex)).unwrap()
    };
    let mark = |table: &mut Table, name: &str, from, to| {
        assert!(table.reads("Growth: "));
        measure(stage, table, name);
        measure_citizen(&stage.capture(), table, from, to);
    };
    table.point(Hands::Pointer, tile);
    let id = before.city;
    let mut world = table.desk.session().world().clone();
    world.apply(&Order::LockCitizen { city: id, tile }).unwrap();
    let from = moved(
        &before.worked_tiles,
        &world.inspect_city(id).unwrap().worked_tiles,
    );
    mark(table, "work", from, tile);
    table.key(Key::W);
    sleep(REPLY_PAUSE);
    assert_eq!(city(table).locked_tiles, [tile]);
    mark(table, "release", tile, from);
    table.push("Release this citizen");
    sleep(REPLY_PAUSE);
    assert_eq!(city(table), before);
}

struct Pair {
    stage: Stage,
    table: Table,
    hands: Rc<RefCell<VirtualHands>>,
    folder: PathBuf,
}

fn open_both(name: &str, prepared: Option<&Session>) -> Pair {
    let folder = fresh_folder(name);
    let mut stage = Stage::open(&folder);
    let shadow = folder.join("shadow");
    if let Some(session) = prepared {
        for saves in [&shadow, &stage.saves()] {
            fs::create_dir_all(saves).unwrap();
            session.save(&saves.join("quicksave.json")).unwrap();
        }
    }
    let mut table = Table::open(shadow, vec2(1128.0, 752.0));
    let hands = Rc::new(RefCell::new(stage.hands()));
    stage.launch();
    let drawn = wait_for("the first frame", || {
        let capture = stage.capture();
        (cursor_marks(&capture, &table, table.app().cursor()) == 6).then_some(capture)
    });
    assert_eq!((drawn.width, drawn.height), (2256, 1504));
    assert!(stage.game_uses_the_graphics_device());
    let mirror = hands.clone();
    table.mirror = Some(Box::new(move |gesture| {
        mirror.borrow_mut().perform(gesture)
    }));
    Pair {
        stage,
        table,
        hands,
        folder,
    }
}

#[test]
#[ignore = "needs a graphics device and the window-check shell"]
fn the_early_rounds_in_a_real_window() {
    rounds_match("window-rounds-early", None, HALFWAY);
}

#[test]
#[ignore = "needs a graphics device and the window-check shell"]
fn the_later_rounds_in_a_real_window() {
    rounds_match("window-rounds-late", Some(&played_to(HALFWAY)), LAST_ROUND);
}

fn rounds_match(name: &str, prepared: Option<&Session>, last_round: u32) {
    let Pair {
        mut stage,
        mut table,
        hands,
        folder,
    } = open_both(name, prepared);
    if prepared.is_some() {
        table.key(Key::F9);
        sleep(REPLY_PAUSE);
    }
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
        sleep(REPLY_PAUSE);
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
    } = open_both("window-picking", None);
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
    } = open_both("window-screens", Some(&prepared));
    send_the_scout_exploring(&stage, &mut table);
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

fn measure(stage: &Stage, table: &mut Table, name: &str) {
    let kept = Path::new(env!("CARGO_TARGET_TMPDIR")).join("captures");
    fs::create_dir_all(&kept).unwrap();
    table.gesture(Gesture::Point(Pos2::new(810.0, 745.0)));
    table.settle();
    sleep(PAINT_PAUSE);
    stage.keep_capture(&kept.join(format!("{name}.png")));
    measure_labels(&stage.capture(), table, name);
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
    table.point(Hands::Keyboard, Hex { column: 1, ..far });
    measure(stage, table, "walk");
    measure_flag(&stage.capture(), table, far);
}
