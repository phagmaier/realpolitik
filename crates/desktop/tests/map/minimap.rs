use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::thread::{self, sleep};
use std::time::Duration;

use desktop::{SHIPPED_RULES, Selection};
use eframe::egui::{Color32, Key, Mesh, Modifiers, PointerButton, Pos2, Rect, Shape, vec2};
use serde_json::{Value, json};
use session::Session;
use sim::{Hex, MapSize};

use crate::measure::{Pair, cursor_marks, open_both_under};
use crate::real_window::{CLEARLY_LIGHTER, Owner, gray, owner};
use crate::table::{Hands, RULES, Table, fresh_folder};
use crate::window::{Capture, Gesture, LAPTOP as LAPTOP_SCREEN, MONITOR as MONITOR_SCREEN, Stage};
use crate::world::everywhere;
use crate::{
    HEX_WIDTH, LAPTOP, MONITOR, ROW_STEP, assert_filled, corners, every, full_size, hop, opened,
    played, size_of,
};

const CONTROL: Modifiers = Modifiers {
    ctrl: true,
    command: true,
    ..Modifiers::NONE
};
const LEAP: u16 = 10;
const DITHER: f32 = 2.0;
const UNEXPLORED: Color32 = Color32::from_rgb(0x91, 0x88, 0x77);
const FRAME: Color32 = Color32::from_rgb(0x1c, 0x28, 0x33);

fn spot(minimap: Rect, hex: Hex, size: MapSize) -> Pos2 {
    let across = HEX_WIDTH * (f32::from(size.columns.get()) + 0.5);
    let down = ROW_STEP * f32::from(size.rows.get() - 1) + 2.0;
    let shift = if hex.row % 2 == 1 { 0.5 } else { 0.0 };
    let x = HEX_WIDTH * (f32::from(hex.column) + shift + 0.5) / across;
    let y = (ROW_STEP * f32::from(hex.row) + 1.0) / down;
    minimap.min + minimap.size() * vec2(x, y)
}

fn press_on(table: &mut Table, hex: Hex) {
    let at = spot(table.minimap().unwrap(), hex, size_of(table));
    table.click(at);
}

fn leave(table: &mut Table) {
    let middle = table.app().projection().area.center();
    table.gesture(Gesture::Point(middle));
    table.settle();
}

fn assert_landed(table: &Table, hex: Hex, context: &str) {
    assert_eq!(table.app().cursor(), hex, "{context}");
    let context = format!("{context}, {hex}");
    assert_filled(table, &context);
    let place = table.app().projection();
    let size = size_of(table);
    let land = crate::land(&place, size);
    let away = place.center_of(hex) - place.area.center();
    let at_an_end = [
        (away.x, land.x_range(), place.area.x_range()),
        (away.y, land.y_range(), place.area.y_range()),
    ];
    for (away, land, view) in at_an_end {
        let stuck = if away < 0.0 {
            view.min - land.min
        } else {
            land.max - view.max
        };
        assert!(away.abs() < 0.1 || stuck.abs() < 0.1, "{context}: {away}");
    }
    let bounds = Rect::from_points(&place.corners(hex));
    assert!(place.area.expand(0.1).contains_rect(bounds), "{context}");
}

fn uncovered(table: &Table, hex: Hex) -> bool {
    let place = table.app().projection();
    !table.is_under_the_minimap(Rect::from_points(&place.corners(hex)))
}

#[test]
fn a_press_lands_on_the_chosen_hex_anywhere() {
    let game = full_size();
    let unit = game.world().observe().map.units[0];
    thread::scope(|scope| {
        for (window, size) in [("laptop", LAPTOP), ("monitor", MONITOR)] {
            for part in 0..4 {
                let game = &game;
                scope.spawn(move || {
                    let name = format!("minimap-{window}-{part}");
                    let mut table = opened(&name, game, size);
                    table.select(Hands::Keyboard, unit.at, Selection::Unit(unit.id));
                    let world = size_of(&table);
                    let rows = every(3, world.rows.get()).into_iter();
                    for row in rows.skip(part).step_by(4) {
                        for column in every(4, world.columns.get()) {
                            let hex = Hex { column, row };
                            press_on(&mut table, hex);
                            assert_landed(&table, hex, &name);
                            leave(&mut table);
                            assert!(uncovered(&table, hex), "{name}: {hex} is covered");
                        }
                    }
                    assert_eq!(table.app().selection(), Selection::Unit(unit.id));
                    assert_eq!(table.app().view().observation, game.world().observe());
                });
            }
        }
    });
}

#[test]
fn dragging_follows_the_pointer_and_stops_at_the_edge() {
    let game = full_size();
    let mut table = opened("minimap-drag", &game, LAPTOP);
    let size = size_of(&table);
    let minimap = table.minimap().unwrap();
    let hex = |column, row| Hex { column, row };
    table.gesture(Gesture::Point(spot(minimap, hex(20, 10), size)));
    table.gesture(Gesture::Button(PointerButton::Primary, true));
    table.settle();
    assert_landed(&table, hex(20, 10), "pressed");
    for (to, lands_on) in [
        (spot(minimap, hex(33, 21), size), hex(33, 21)),
        (spot(minimap, hex(79, 51), size), hex(79, 51)),
        (minimap.right_bottom() + vec2(90.0, 30.0), hex(79, 51)),
        (minimap.left_top() - vec2(200.0, 40.0), hex(0, 0)),
    ] {
        table.gesture(Gesture::Point(to));
        table.settle();
        assert_landed(&table, lands_on, "dragged");
        assert_eq!(table.minimap(), Some(minimap), "the minimap holds still");
    }
    table.gesture(Gesture::Button(PointerButton::Primary, false));
    table.settle();
    assert_eq!(table.app().selection(), Selection::Nothing);
    assert_landed(&table, hex(0, 0), "released");

    let before = table.app().projection().center_of(hex(0, 0));
    let at = spot(minimap, hex(40, 20), size);
    table.click_with(PointerButton::Secondary, at);
    table.settle();
    assert_eq!(
        table.app().cursor(),
        hex(0, 0),
        "a right-click does nothing"
    );
    assert_eq!(table.app().projection().center_of(hex(0, 0)), before);
}

fn leaps(from: u16, to: u16, [back, on]: [Key; 2]) -> (Key, u16, u16) {
    let key = if to < from { back } else { on };
    let away = from.abs_diff(to);
    (key, away / LEAP, away % LEAP)
}

fn leap_to(table: &mut Table, hex: Hex) {
    let at = table.app().cursor();
    let ways = [
        leaps(at.column, hex.column, [Key::ArrowLeft, Key::ArrowRight]),
        leaps(at.row, hex.row, [Key::ArrowUp, Key::ArrowDown]),
    ];
    for (key, far, _) in ways {
        for _ in 0..far {
            table.key_with(CONTROL, key);
            assert_landed(table, table.app().cursor(), "leaped");
        }
    }
    for (key, _, near) in ways {
        for _ in 0..near {
            hop(table, Modifiers::NONE, key);
        }
    }
    assert_eq!(table.app().cursor(), hex);
}

#[test]
fn the_keyboard_leaps_ten_hexes_and_stops_at_the_edge() {
    let mut table = opened("minimap-keys", &full_size(), LAPTOP);
    let size = size_of(&table);
    let inland = [(17, 43), (62, 8), (40, 26)].map(|(column, row)| Hex { column, row });
    for hex in corners(size).into_iter().chain(inland) {
        leap_to(&mut table, hex);
        assert!(uncovered(&table, hex), "{hex} is covered");
    }
    for (key, edge) in [
        (Key::ArrowLeft, Hex { column: 0, row: 26 }),
        (Key::ArrowUp, Hex { column: 0, row: 0 }),
        (Key::ArrowRight, Hex { column: 79, row: 0 }),
        (
            Key::ArrowDown,
            Hex {
                column: 79,
                row: 51,
            },
        ),
    ] {
        for _ in 0..9 {
            table.key_with(CONTROL, key);
        }
        assert_landed(&table, edge, "at the edge");
    }
}

#[test]
fn it_steps_aside_for_the_cursor_but_not_from_under_the_pointer() {
    let mut table = opened("minimap-aside", &full_size(), LAPTOP);
    let usual = table.minimap().unwrap();
    let corner = Hex {
        column: 79,
        row: 51,
    };
    press_on(&mut table, corner);
    assert_eq!(table.minimap(), Some(usual), "it stays under the pointer");
    press_on(&mut table, corner);
    assert_eq!(table.app().cursor(), corner);
    leave(&mut table);
    let aside = table.minimap().unwrap();
    assert!(aside.right() < usual.left());
    assert_eq!(aside.bottom(), usual.bottom());
    press_on(
        &mut table,
        Hex {
            column: 40,
            row: 26,
        },
    );
    leave(&mut table);
    assert_eq!(table.minimap(), Some(usual), "it returns");

    table.gesture(Gesture::Point(usual.center()));
    leap_to(&mut table, corner);
    table.settle();
    assert_eq!(
        table.minimap(),
        Some(aside),
        "a resting pointer holds nothing"
    );
}

#[test]
fn it_hides_and_returns_by_button_and_by_key() {
    let mut table = opened("minimap-hidden", &full_size(), LAPTOP);
    let usual = table.minimap();
    assert!(usual.is_some());
    table.push("Hide the minimap");
    table.settle();
    assert_eq!(table.minimap(), None);
    table.push("Show the minimap");
    table.settle();
    assert_eq!(table.minimap(), usual);
    table.key(Key::V);
    assert_eq!(table.minimap(), None);
    let before = table.app().cursor();
    table.key_with(CONTROL, Key::ArrowDown);
    assert_eq!(table.app().cursor().row, before.row + LEAP);
    table.key(Key::V);
    assert_eq!(table.minimap(), usual);
}

struct Picture {
    area: Rect,
    land: Arc<Mesh>,
    frame: Rect,
    shapes: Vec<Shape>,
}

fn picture(table: &Table) -> Picture {
    let area = table.minimap().unwrap();
    let shapes = table.shapes().into_iter();
    let shapes = shapes.filter(|(_, clip)| *clip == area);
    let shapes: Vec<_> = shapes.map(|(shape, _)| shape).collect();
    let mut land = None;
    let mut frame = None;
    for shape in &shapes {
        match shape {
            Shape::Mesh(mesh) => land = Some(mesh.clone()),
            Shape::Rect(rect) if rect.stroke.color == FRAME => frame = Some(rect.rect),
            _ => {}
        }
    }
    assert!(matches!(&shapes[0], Shape::Rect(blank) if blank.fill == UNEXPLORED));
    Picture {
        area,
        land: land.unwrap(),
        frame: frame.unwrap(),
        shapes,
    }
}

fn colors_at(land: &Mesh, at: Pos2) -> Vec<Color32> {
    let side = |a: Pos2, b: Pos2| (b - a).rot90().dot(at - a);
    let mut colors = Vec::new();
    for corners in land.triangles() {
        let [a, b, c] = corners.map(|index| land.vertices[index as usize]);
        let sides = [side(a.pos, b.pos), side(b.pos, c.pos), side(c.pos, a.pos)];
        if sides.iter().all(|&side| side >= 0.0) || sides.iter().all(|&side| side <= 0.0) {
            colors.push(a.color);
        }
    }
    colors
}

#[test]
fn the_frame_marks_the_part_in_view() {
    let mut table = opened("minimap-frame", &full_size(), LAPTOP);
    let size = size_of(&table);
    press_on(
        &mut table,
        Hex {
            column: 40,
            row: 26,
        },
    );
    for zoom in [Key::Equals, Key::Minus, Key::Minus, Key::Minus] {
        table.key(zoom);
        let place = table.app().projection();
        let Picture { area, frame, .. } = picture(&table);
        let shown = crate::land(&place, size);
        for (corner, seen) in [(frame.min, place.area.min), (frame.max, place.area.max)] {
            let expected = area.min + (seen - shown.min) / shown.size() * area.size();
            assert!(corner.distance(expected) < 0.1, "{corner} not {expected}");
        }
    }
}

fn country(hidden: &Value) -> Session {
    let mut tiles = vec![
        json!({"at": {"column": 6, "row": 6}, "terrain": "hill"}),
        json!({"at": {"column": 7, "row": 5}, "terrain": "coast"}),
    ];
    for column in 14..40 {
        for row in 0..24 {
            let mut tile = hidden.clone();
            tile["at"] = json!({"column": column, "row": row});
            tiles.push(tile);
        }
    }
    let world = json!({
        "map": {"columns": 40, "rows": 24, "tiles": tiles},
        "city_center": {"food": 3, "production": 2}, "buildings": [],
        "settler": {"id": 1, "at": {"column": 5, "row": 5}}
    });
    Session::new(serde_json::from_value(world).unwrap(), RULES).unwrap()
}

#[test]
fn worlds_that_differ_out_of_sight_look_the_same() {
    let hidden = [
        json!({"terrain": "coast"}),
        json!({"terrain": "mountain"}),
        json!({"terrain": "plain", "climate": "desert"}),
    ];
    let mut pictures = hidden.iter().enumerate().map(|(index, hidden)| {
        let name = format!("minimap-hidden-{index}");
        let mut table = opened(&name, &country(hidden), LAPTOP);
        let first = picture(&table).shapes;
        press_on(
            &mut table,
            Hex {
                column: 30,
                row: 12,
            },
        );
        assert_eq!(
            table.app().cursor(),
            Hex {
                column: 30,
                row: 12
            }
        );
        (first, picture(&table).shapes)
    });
    let first = pictures.next().unwrap();
    assert!(pictures.all(|other| other == first));
}

#[test]
fn it_draws_known_land_and_nothing_else() {
    let game = played(Session::campaign(SHIPPED_RULES, 1).unwrap(), 30);
    let seen = game.world().observe();
    let folder = fresh_folder("minimap-known");
    let mut table = Table::open_under(SHIPPED_RULES, folder, LAPTOP);
    table.start(game);
    let size = size_of(&table);
    let Picture { area, land, .. } = picture(&table);
    let mut known = 0;
    for hex in everywhere() {
        let colors = colors_at(&land, spot(area, hex, size));
        assert!(!colors.contains(&UNEXPLORED));
        let is_known = seen.map.tiles.contains_key(&hex);
        assert_eq!(!colors.is_empty(), is_known, "{hex}");
        known += usize::from(is_known);
    }
    println!("{known} hexes known of {}", 80 * 52);
    assert!((200..2000).contains(&known));
}

fn keep(capture: &str, stage: &Stage) -> Capture {
    let kept = Path::new(env!("CARGO_TARGET_TMPDIR")).join("captures");
    std::fs::create_dir_all(&kept).unwrap();
    stage.keep_capture(&kept.join(format!("{capture}.png")));
    stage.capture()
}

fn measure_land(capture: &Capture, table: &Table, window: &str) {
    let seen = &table.app().view().observation;
    let Picture { area, frame, .. } = picture(table);
    let near_the_frame = |at| frame.expand(4.0).contains(at) && !frame.shrink(4.0).contains(at);
    let mut levels: BTreeMap<Option<Owner>, Vec<f32>> = BTreeMap::new();
    for hex in everywhere() {
        let at = spot(area, hex, size_of(table));
        if !near_the_frame(at) {
            let tiles = &seen.map.tiles;
            let kind = tiles.get(&hex).map(|_| owner(seen, hex));
            let level = gray(capture.at(at));
            levels.entry(kind).or_default().push(level);
        }
    }
    for (kind, levels) in &mut levels {
        levels.sort_by(f32::total_cmp);
        let [darkest, lightest] = [levels[0], levels[levels.len() - 1]];
        let count = levels.len();
        println!("{window}: {kind:?}, {count} hexes, gray {darkest:.0} to {lightest:.0}");
    }
    let share = |kind, accept: &dyn Fn(f32) -> bool| {
        let levels = &levels[&kind];
        let accepted = levels.iter().filter(|&&level| accept(level)).count();
        accepted as f32 / levels.len() as f32
    };
    let blank = gray(UNEXPLORED);
    let is_blank = |level: f32| (level - blank).abs() < DITHER;
    let is_darker = |level: f32| level <= blank - CLEARLY_LIGHTER;
    let is_lighter = |level: f32| level >= blank + CLEARLY_LIGHTER;
    assert_eq!(share(None, &is_blank), 1.0);
    assert_eq!(share(Some(Owner::Player), &is_darker), 1.0);
    assert_eq!(share(Some(Owner::Nobody), &is_lighter), 1.0);
    let within_dashes = share(Some(Owner::Rival), &is_lighter);
    println!("{window}: {within_dashes:.2} of foreign land is light between its dashes");
    assert!(within_dashes > 0.8);
}

#[test]
#[ignore = "needs a graphics device and the window-check shell"]
fn real_window_jumps_across_the_world() {
    let game = played(Session::campaign(SHIPPED_RULES, 1).unwrap(), 60);
    for (window, screen) in [("laptop", LAPTOP_SCREEN), ("monitor", MONITOR_SCREEN)] {
        let name = format!("window-minimap-{window}");
        let Pair {
            mut stage,
            mut table,
            ..
        } = open_both_under(SHIPPED_RULES, &name, &game, screen);
        sleep(Duration::from_millis(200));
        let capture = keep(&format!("minimap-{window}"), &stage);
        measure_land(&capture, &table, window);
        for hex in corners(size_of(&table)) {
            press_on(&mut table, hex);
            leave(&mut table);
            sleep(Duration::from_millis(100));
            let capture = keep(
                &format!("minimap-{window}-{}-{}", hex.column, hex.row),
                &stage,
            );
            assert_eq!(table.app().cursor(), hex);
            assert!(cursor_marks(&capture, &table, hex) >= 5, "{hex}");
        }
        let inland = Hex {
            column: 33,
            row: 24,
        };
        leap_to(&mut table, inland);
        sleep(Duration::from_millis(100));
        let capture = keep(&format!("minimap-{window}-keys"), &stage);
        assert!(cursor_marks(&capture, &table, inland) >= 5, "{inland}");
        assert!(stage.close_game(), "the game closed cleanly");
    }
}
