use std::collections::BTreeMap;
use std::path::Path;
use std::thread::sleep;
use std::time::Duration;

use desktop::{Projection, Selection};
use eframe::egui::{Color32, Key, Pos2, Rect, Vec2, pos2, vec2};
use sim::{Hex, Observation, Order};

use crate::measure::{Pair, lettering, near, open_both};
use crate::table::{Hands, Table};
use crate::window::{Capture, LAPTOP, Stage};
use crate::{
    HUMAN, PLACED, USUAL, ZOOMS, full_size, hexes_in_view, opening_at, worked_away_from_the_banner,
    zoom_to,
};

const PAINT_PAUSE: Duration = Duration::from_millis(100);
const SCOUTS_NEAR_A_RIVAL: u32 = 12;
const VISIBLY_DIFFERENT: f32 = 3.0;
const DARK: f32 = 120.0;
const UNEXPLORED: f32 = 143.0;
const CLEARLY_LIGHTER: f32 = 15.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Owner {
    Nobody,
    Player,
    Rival,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Sight {
    Seen,
    Remembered,
}

pub fn gray(color: Color32) -> f32 {
    0.299 * f32::from(color.r()) + 0.587 * f32::from(color.g()) + 0.114 * f32::from(color.b())
}

fn main_color(capture: &Capture, area: Rect) -> Color32 {
    let mut colors: BTreeMap<[u8; 4], usize> = BTreeMap::new();
    for (_, color) in capture.within(area) {
        *colors.entry(color.to_array()).or_default() += 1;
    }
    let (&[red, green, blue, _], _) = colors.iter().max_by_key(|&(_, count)| count).unwrap();
    Color32::from_rgb(red, green, blue)
}

fn owner(seen: &Observation, hex: Hex) -> Owner {
    if seen.cities.iter().any(|city| city.territory.contains(&hex)) {
        Owner::Player
    } else if seen.map.tiles[&hex].foreign_owner.is_some() {
        Owner::Rival
    } else {
        Owner::Nobody
    }
}

fn show(stage: &Stage, table: &mut Table, hex: Hex, name: &str) -> Capture {
    table.point(Hands::Keyboard, hex);
    table.key(Key::C);
    sleep(PAINT_PAUSE);
    let kept = Path::new(env!("CARGO_TARGET_TMPDIR")).join("captures");
    std::fs::create_dir_all(&kept).unwrap();
    stage.keep_capture(&kept.join(format!("map-{name}.png")));
    stage.capture()
}

fn sample(place: &Projection, hex: Hex) -> Rect {
    Rect::from_center_size(place.center_of(hex), Vec2::splat(place.radius))
}

#[test]
#[ignore = "needs a graphics device and the window-check shell"]
fn ownership_and_knowledge_differ_in_gray() {
    let game = opening_at(SCOUTS_NEAR_A_RIVAL);
    let Pair {
        mut stage,
        mut table,
        ..
    } = open_both("window-map-gray", Some(&game), LAPTOP);
    table.key(Key::F9);
    zoom_to(&mut table, 0);
    let seen = game.world().observe();
    let mut fills: BTreeMap<(String, Sight, Owner), Vec<f32>> = BTreeMap::new();
    let mut unexplored = Vec::new();
    for column in [4, 10, 16] {
        let name = format!("gray-{column}");
        let capture = show(&stage, &mut table, Hex { column, row: 4 }, &name);
        let place = table.app().projection();
        for hex in hexes_in_view(&table) {
            let sight = if seen.map.visible.contains(&hex) {
                Sight::Seen
            } else {
                Sight::Remembered
            };
            let terrain = format!("{:?}", seen.map.tiles[&hex].tile.terrain);
            let kind = (terrain, sight, owner(&seen, hex));
            let fill = gray(main_color(&capture, sample(&place, hex)));
            fills.entry(kind).or_default().push(fill);
        }
        let everywhere = (0..20).flat_map(|column| (0..8).map(move |row| Hex { column, row }));
        let unknown = everywhere.filter(|hex| !seen.map.tiles.contains_key(hex));
        let whole = |hex: &Hex| place.area.contains_rect(sample(&place, *hex));
        unexplored.extend(
            unknown
                .filter(whole)
                .map(|hex| gray(main_color(&capture, sample(&place, hex)))),
        );
    }
    let level = |fills: &[f32]| {
        let (low, high) = fills
            .iter()
            .fold((f32::MAX, f32::MIN), |(low, high), &fill| {
                (low.min(fill), high.max(fill))
            });
        assert!(high - low < 1.0, "{low} to {high}");
        low
    };
    let blank = level(&unexplored);
    println!("unexplored: gray {blank:.0} on {} hexes", unexplored.len());
    assert!((blank - UNEXPLORED).abs() < 1.0);
    let levels: BTreeMap<_, _> = fills
        .iter()
        .map(|(kind, fills)| (kind.clone(), level(fills)))
        .collect();
    let mut compared = 0;
    for ((terrain, sight, owner), &fill) in &levels {
        println!("{terrain}, {sight:?}, {owner:?}: gray {fill:.0}");
        assert!(fill >= blank + CLEARLY_LIGHTER);
        for ((other_terrain, other_sight, other_owner), &other) in &levels {
            if terrain == other_terrain && sight == other_sight && owner < other_owner {
                let apart = (fill - other).abs();
                println!("  {owner:?} and {other_owner:?} are {apart:.1} apart");
                assert!(apart >= VISIBLY_DIFFERENT);
                compared += 1;
            }
        }
    }
    assert!(
        compared >= 3,
        "only {compared} pairs of owners were in view"
    );
    assert!(stage.close_game(), "the game closed cleanly");
}

fn dark_share(capture: &Capture, [from, to]: [Pos2; 2]) -> f32 {
    let steps = (from.distance(to) * capture.pixels_per_point) as usize;
    let along = (0..steps).map(|step| from.lerp(to, (step as f32 + 0.5) / steps as f32));
    let dark = along.filter(|&at| gray(capture.at(at)) < DARK).count();
    dark as f32 / steps as f32
}

fn border_line(place: &Projection, hex: Hex, side: usize) -> [Pos2; 2] {
    let center = place.center_of(hex);
    let corners = place.corners(hex);
    [side, (side + 1) % 6].map(|corner| center + (corners[corner] - center) * 0.95)
}

#[test]
#[ignore = "needs a graphics device and the window-check shell"]
fn borders_and_placed_citizens_read_at_every_zoom() {
    let mut game = full_size();
    let seen = game.world().observe();
    let city = seen.cities[5].clone();
    let tiles = &game.world().map().tiles;
    let mut worked = worked_away_from_the_banner(&city);
    let tile = worked.find(|at| tiles[at].tile.road.is_none()).unwrap();
    let place_citizen = Order::LockCitizen {
        city: city.city,
        tile,
    };
    game.play(HUMAN, &place_citizen).unwrap();
    let Pair {
        mut stage,
        mut table,
        ..
    } = open_both("window-map-marks", Some(&game), LAPTOP);
    table.key(Key::F9);
    let mut darkest = f32::MAX;
    for level in 0..ZOOMS {
        zoom_to(&mut table, level);
        let mut shares = BTreeMap::new();
        for column in [16, 20, 24] {
            let hex = Hex { column, row: 18 };
            let name = format!("borders-{level}-{column}");
            let capture = show(&stage, &mut table, hex, &name);
            measure_borders(&capture, &table, &seen, &mut shares);
            darkest = darkest.min(darkest_land(&capture, &table));
        }
        compare_borders(&shares, table.app().projection().radius);
    }
    println!("darkest land: gray {darkest:.0}");
    assert!(darkest >= UNEXPLORED + CLEARLY_LIGHTER);
    table.select(Hands::Keyboard, city.at, Selection::City(city.city));
    for level in 0..ZOOMS {
        zoom_to(&mut table, level);
        let capture = show(&stage, &mut table, tile, &format!("citizen-{level}"));
        measure_placed(&capture, &table, tile);
        measure_contrast(&capture, &table);
    }
    assert!(stage.close_game(), "the game closed cleanly");
}

fn darkest_land(capture: &Capture, table: &Table) -> f32 {
    let place = table.app().projection();
    let units = &table.app().view().observation.map.units;
    let mut shown = hexes_in_view(table);
    shown.retain(|hex| units.iter().all(|unit| unit.at != *hex));
    let fills = shown.iter().map(|&hex| {
        let middle = Rect::from_center_size(place.center_of(hex), Vec2::splat(place.radius * 0.5));
        gray(main_color(capture, middle))
    });
    fills.filter(|&fill| fill > DARK).fold(f32::MAX, f32::min)
}

fn measure_borders(
    capture: &Capture,
    table: &Table,
    seen: &Observation,
    shares: &mut BTreeMap<Owner, Vec<f32>>,
) {
    let place = table.app().projection();
    let mut shown = hexes_in_view(table);
    shown.retain(|hex| seen.map.tiles[hex].tile.improvement.is_none());
    for &hex in &shown {
        let center = place.center_of(hex);
        let corners = place.corners(hex);
        for side in 0..6 {
            let middle = corners[side].lerp(corners[(side + 1) % 6], 0.5);
            let across = center + (middle - center) * 2.0;
            let close = |other: &&Hex| place.center_of(**other).distance(across) < 1.0;
            let Some(&other) = shown.iter().find(close) else {
                continue;
            };
            let kind = owner(seen, hex);
            let is_border = kind != Owner::Nobody && owner(seen, other) != kind;
            let is_open = kind == Owner::Nobody && owner(seen, other) == kind;
            let has_river = seen
                .map
                .rivers
                .iter()
                .any(|banks| banks.contains(&hex) && banks.contains(&other));
            if (is_border || is_open) && !has_river {
                let share = dark_share(capture, border_line(&place, hex, side));
                shares.entry(kind).or_default().push(share);
            }
        }
    }
}

fn compare_borders(shares: &BTreeMap<Owner, Vec<f32>>, radius: f32) {
    let middle = |owner| {
        let mut shares = shares[&owner].clone();
        shares.sort_by(f32::total_cmp);
        shares[shares.len() / 2]
    };
    let [own, foreign, open] = [Owner::Player, Owner::Rival, Owner::Nobody].map(middle);
    println!(
        "radius {radius:.1}: dark along {:.0}% of own borders, {:.0}% of foreign, {:.0}% of open edges",
        own * 100.0,
        foreign * 100.0,
        open * 100.0
    );
    assert!(own > 0.95 && (0.4..0.85).contains(&foreign) && open < 0.05);
}

fn measure_contrast(capture: &Capture, table: &Table) {
    let texts = table.map_texts();
    let contrasts = texts.iter().map(|(text, rect)| {
        let contrast = lettering(capture, *rect).contrast;
        assert!(contrast >= 4.5, "{text} at {rect}: {contrast}");
        contrast
    });
    let faintest = contrasts.fold(f32::INFINITY, f32::min);
    println!("{} texts, weakest contrast {faintest:.1}", texts.len());
}

fn measure_placed(capture: &Capture, table: &Table, tile: Hex) {
    let place = table.app().projection();
    let hex = Rect::from_points(&place.corners(tile));
    let pixel = 1.0 / capture.pixels_per_point;
    let mut square = Rect::NOTHING;
    for (at, color) in capture.within(hex) {
        if near(color, PLACED, 6) {
            square.extend_with((at.to_vec2() * pixel).to_pos2());
        }
    }
    assert!(square.is_positive(), "no placed citizen");
    let edge = 2.5;
    let above = Rect::from_min_max(
        pos2(hex.left(), hex.top()),
        pos2(hex.right(), square.top() - edge),
    );
    let fill = main_color(capture, sample(&place, tile));
    let inked = |rect: Rect| {
        capture
            .within(rect)
            .any(|(_, color)| gray(color) < gray(fill) - 40.0)
    };
    let row = |y: f32| Rect::from_min_size(pos2(square.left(), y), vec2(square.width(), pixel));
    let mut gap = 0.0;
    while above.bottom() - gap > above.top() && !inked(row(above.bottom() - gap - pixel)) {
        gap += pixel;
    }
    println!(
        "radius {:.1}: placed citizen {:.0} points wide, {gap:.1} clear points above it",
        place.radius,
        square.width()
    );
    assert!(gap >= 1.0);
    assert!(
        place.radius < USUAL || above.bottom() - gap > above.top(),
        "no yields above"
    );
}
