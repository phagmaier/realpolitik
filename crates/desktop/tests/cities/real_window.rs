use std::thread::sleep;
use std::time::Duration;

use desktop::Selection;
use eframe::egui::{Color32, Key, Pos2, Rect, pos2};
use session::Session;
use sim::{CityView, Hex};

use crate::measure::{Pair, lettering, measure, near, open_both};
use crate::table::{Hands, Table};
use crate::window::{Capture, Display, LAPTOP, MONITOR};
use crate::{FARTHEST, banner, center_on, expected_banner, games_every};

const FILLED: Color32 = Color32::from_rgb(0xf4, 0xb9, 0x1f);
const TRACK: Color32 = Color32::from_rgb(0x15, 0x3b, 0x6e);
const REPLY_PAUSE: Duration = Duration::from_millis(100);
const WITH_IDLE_CITIES: u32 = 40;
const WITH_LONG_CHOICES: u32 = 51;

#[test]
#[ignore = "needs a graphics device and the window-check shell"]
fn banners_and_choices_on_the_laptop() {
    banners_and_choices("laptop", LAPTOP);
}

#[test]
#[ignore = "needs a graphics device and the window-check shell"]
fn banners_and_choices_on_a_monitor() {
    banners_and_choices("monitor", MONITOR);
}

fn foreign_cities(game: &Session) -> Vec<Hex> {
    let tiles = game.world().observe().map.tiles.into_iter();
    let cities = tiles.filter(|(_, seen)| seen.foreign_city.is_some());
    cities.map(|(at, _)| at).collect()
}

fn banners_and_choices(name: &str, screen: Display) {
    for round in [WITH_IDLE_CITIES, WITH_LONG_CHOICES] {
        let name = format!("{name}-{round}");
        let game = games_every(round, &format!("{name}-copy")).remove(0);
        let Pair {
            mut stage,
            mut table,
            ..
        } = open_both(&format!("window-{name}"), Some(&game), screen);
        table.key(Key::F9);
        sleep(REPLY_PAUSE);
        let cities = game.world().observe().cities;
        for _ in 0..FARTHEST {
            table.key(Key::Minus);
        }
        let foreign: Vec<_> = foreign_cities(&game);
        let near_a_rival = cities.iter().map(|city| city.at);
        let near_a_rival = near_a_rival.min_by_key(|own| {
            let away = foreign.iter().map(|at| at.distance(*own));
            away.min()
        });
        center_on(&mut table, near_a_rival.unwrap());
        measure(&stage, &mut table, &format!("banners-{name}"));
        let capture = stage.capture();
        let texts = table.map_texts();
        assert!(texts.iter().any(|(text, _)| text == "Phoenicia"));
        measure_texts(&capture, &texts, "banners");
        let mut shown = 0;
        for city in &cities {
            if banner(&table, city.at) == expected_banner(&table, city) {
                measure_growth(&capture, &table, city);
                shown += 1;
            }
        }
        assert!(shown >= 2, "{shown} whole banners in view");
        for city in &cities {
            table.select(Hands::Keyboard, city.at, Selection::City(city.city));
            let name = format!("choices-{name}-{}", city.city.0);
            measure(&stage, &mut table, &name);
            let buttons = table.buttons();
            let rows = buttons.iter().filter(|(name, _)| name.starts_with("Add "));
            let rows: Vec<_> = rows.map(|(_, rect)| *rect).collect();
            let mut texts = table.painted();
            texts.retain(|(_, rect)| rows.iter().any(|row| row.contains_rect(*rect)));
            assert!(texts.len() >= 3 * rows.len(), "{texts:?}");
            measure_texts(&stage.capture(), &texts, "choices");
            table.key(Key::Escape);
        }
        assert!(stage.close_game(), "the game closed cleanly");
    }
}

fn measure_texts(capture: &Capture, texts: &[(String, Rect)], what: &str) {
    let mut faintest = f32::INFINITY;
    for (text, rect) in texts {
        let found = lettering(capture, *rect);
        if text != "–" {
            let height = found.ink.height() / capture.pixels_per_point;
            assert!(height >= 6.0, "{what}: {text} is {height} points high");
        }
        assert!(found.contrast >= 4.5, "{what}: {text} {}", found.contrast);
        faintest = faintest.min(found.contrast);
    }
    println!(
        "{what}: {} drawn texts, weakest contrast {faintest:.1}",
        texts.len()
    );
}

fn measure_growth(capture: &Capture, table: &Table, city: &CityView) {
    let texts = table.map_texts();
    let middle = table.app().projection().center_of(city.at);
    let near_city = |rect: &Rect| rect.center().distance(middle) < 60.0;
    let name = &expected_banner(table, city)[1];
    let found = texts
        .iter()
        .find(|(text, rect)| text == name && near_city(rect));
    let below = found.unwrap().1.center_bottom() + eframe::egui::vec2(0.0, 2.5);
    let is = |at: Pos2, color| near(capture.at(at), color, 24);
    let half = 1.0 / capture.pixels_per_point;
    let reach = |step: f32| {
        let mut x = below.x;
        while is(pos2(x + step, below.y), FILLED) || is(pos2(x + step, below.y), TRACK) {
            x += step;
        }
        x
    };
    let (left, right) = (reach(-half), reach(half));
    let width = right - left;
    let mut filled = 0.0;
    let mut x = left;
    while x <= right {
        filled += if is(pos2(x, below.y), FILLED) {
            half
        } else {
            0.0
        };
        x += half;
    }
    let stored = city.food_stored.hundredths() as f32;
    let share = (stored / city.food_to_grow.hundredths() as f32).min(1.0);
    println!(
        "{name}: bar {width:.0} points wide, {:.0}% filled for {:.0}% of the food",
        100.0 * filled / width,
        100.0 * share
    );
    assert!(width > 40.0);
    assert!((filled / width - share).abs() < 0.04);
}
