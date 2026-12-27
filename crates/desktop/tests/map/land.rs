use eframe::egui::{Key, Vec2};
use serde_json::json;
use session::Session;
use sim::Hex;

use crate::measure::{Pair, measure, open_both};
use crate::table::{Hands, RULES, overlapping};
use crate::window::{LAPTOP as LAPTOP_SCREEN, MONITOR as MONITOR_SCREEN};
use crate::{LAPTOP, MONITOR, opened};

const PANEL_MARGIN: f32 = 12.0;
const NAMES: [&str; 6] = [
    "Plain with a farm",
    "Desert floodplain with a farm",
    "Tropical marsh",
    "Cold woodland",
    "Steppe hill",
    "Desert oasis",
];

fn hex(column: u16) -> Hex {
    Hex { column, row: 1 }
}

fn land() -> Session {
    let tiles = json!([
        {"at": hex(1), "improvement": "farm"},
        {"at": hex(2), "climate": "desert", "feature": "floodplain", "improvement": "farm"},
        {"at": hex(3), "climate": "tropical", "feature": "marsh"},
        {"at": hex(4), "climate": "cold", "terrain": "woodland"},
        {"at": hex(5), "climate": "steppe", "terrain": "hill"},
        {"at": hex(6), "climate": "desert", "feature": "oasis"}
    ]);
    let world = json!({
        "map": {"columns": 9, "rows": 3, "tiles": tiles},
        "city_center": {"food": 3}, "buildings": [],
        "settler": {"id": 1, "at": hex(3)},
        "cities": [{"owner": 1, "at": hex(4)}]
    });
    Session::new(serde_json::from_value(world).unwrap(), RULES).unwrap()
}

fn names_fit(name: &str, size: Vec2) {
    let mut table = opened(&format!("land-{name}"), &land(), size);
    for (column, name) in (1..).zip(NAMES) {
        table.point(Hands::Keyboard, hex(column));
        let texts = table.painted();
        let (_, place) = texts.iter().find(|(text, _)| text == name).unwrap();
        let position = format!("Column {column}, row 1");
        let (_, position) = texts.iter().find(|(text, _)| *text == position).unwrap();
        let is_beside = place.right() < position.left();
        assert!(is_beside || place.bottom() <= position.top(), "{name}");
        for text in [place, position] {
            assert!(text.right() <= size.x - PANEL_MARGIN, "{name}: {text}");
        }
        assert_eq!(overlapping(&texts), None, "{name}");
    }
}

#[test]
fn a_hex_is_named_by_its_climate_and_feature() {
    names_fit("laptop", LAPTOP);
    names_fit("monitor", MONITOR);
}

#[test]
#[ignore = "needs a graphics device and the window-check shell"]
fn real_window_shows_the_whole_name_of_a_hex() {
    let game = land();
    for (screen, display) in [("laptop", LAPTOP_SCREEN), ("monitor", MONITOR_SCREEN)] {
        let folder = format!("window-land-{screen}");
        let Pair {
            stage, mut table, ..
        } = open_both(&folder, Some(&game), display);
        table.key(Key::F9);
        for (column, name) in (1..).zip(NAMES) {
            table.point(Hands::Keyboard, hex(column));
            measure(&stage, &mut table, &format!("land-{screen}-{column}"));
            assert!(table.reads(name), "{name}");
        }
    }
}
