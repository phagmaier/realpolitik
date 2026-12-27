use std::collections::BTreeMap;
use std::f32::consts::PI;
use std::fmt::Write;
use std::sync::Arc;

use desktop::{Projection, SHIPPED_RULES};
use eframe::egui::{Key, Mesh, Pos2, Rect, Shape, Vec2, vec2};
use serde_json::{Value, json};
use session::Session;
use sim::Hex;

use crate::improvements::{ADDED, landscape, with_improvements};
use crate::measure::{Pair, open_both_under};
use crate::real_window::{gray, measure_contrast, photograph};
use crate::table::{Hands, Table};
use crate::window::{Capture, LAPTOP as LAPTOP_SCREEN, MONITOR as MONITOR_SCREEN};
use crate::{LAPTOP, ZOOMS, opened, opening_at, zoom_to};

const COLUMNS: u16 = 52;
const ROWS: u16 = 40;
const CLIMATES: [&str; 5] = ["temperate", "tropical", "steppe", "desert", "cold"];
const TOWNS: [u16; 5] = [1, 3, 6, 9, 14];
const BANDS: usize = 4;
const SHADES: usize = 6;
const DIRECTIONS: usize = 6;
const READ_RIGHT: f32 = 0.95;
const EACH_READ_RIGHT: f32 = 0.75;
const HIDDEN_AT_MOST: f32 = 1.0 / 3.0;

type Portrait = Vec<f32>;

fn hex(column: u16, row: u16) -> Hex {
    Hex { column, row }
}

fn lands() -> Vec<Value> {
    let mut lands = Vec::new();
    for climate in CLIMATES {
        for terrain in ["plain", "hill", "woodland"] {
            lands.push(json!({"terrain": terrain, "climate": climate}));
        }
    }
    lands.push(json!({"terrain": "mountain"}));
    lands.push(json!({"terrain": "coast"}));
    lands.push(json!({"climate": "tropical", "feature": "marsh"}));
    lands.push(json!({"climate": "desert", "feature": "floodplain"}));
    lands.push(json!({"climate": "desert", "feature": "oasis"}));
    lands
}

fn works(rules: &str) -> Vec<Value> {
    let rules: Value = serde_json::from_str(rules).unwrap();
    let entries = rules["entries"].as_object().unwrap().iter();
    let deposits: Vec<_> = entries
        .clone()
        .filter_map(|(id, entry)| {
            let resource = entry["source"].get("resource")?;
            Some((resource["improvement"].clone(), id))
        })
        .collect();
    let improvements = entries.filter_map(|(id, entry)| {
        let improvement = entry["source"].get("improvement")?;
        let terrain = improvement.get("terrain")?;
        let mut tile = json!({"terrain": terrain, "improvement": id});
        if improvement.get("only_on_deposit").is_some() {
            let mut deposits = deposits.iter();
            tile["resource"] = json!(deposits.find(|(improvement, _)| improvement == id)?.1);
        }
        Some(tile)
    });
    improvements.collect()
}

struct Country {
    game: Session,
    kinds: BTreeMap<Hex, String>,
    towns: BTreeMap<Hex, u16>,
}

fn country(rules: &str, tiles: &[Value]) -> Country {
    let mut towns = BTreeMap::new();
    for row in (2..ROWS - 1).step_by(4) {
        for column in (2..COLUMNS - 1).step_by(4) {
            let size = usize::from(column / 4 + 2 * (row / 4)) % TOWNS.len();
            towns.insert(hex(column, row), TOWNS[size]);
        }
    }
    let spots = (0..COLUMNS * ROWS).map(|index| hex(index % COLUMNS, index / COLUMNS));
    let mut spots: Vec<_> = spots.filter(|at| !towns.contains_key(at)).collect();
    spots.sort_by_key(|at| {
        let place = u32::from(at.row) * u32::from(COLUMNS) + u32::from(at.column);
        place.wrapping_mul(0x9e37_79b1).rotate_left(11)
    });
    let mut kinds = BTreeMap::new();
    let mut placed = Vec::new();
    for (at, tile) in spots.into_iter().zip(tiles.iter().cycle()) {
        let mut tile = tile.clone();
        let mut name = String::new();
        let parts = tile.as_object().unwrap().values();
        for part in parts.filter_map(Value::as_str) {
            write!(name, "{part} ").unwrap();
        }
        kinds.insert(at, name.trim_end().into());
        tile["at"] = json!(at);
        placed.push(tile);
    }
    let cities = towns.iter().map(|(at, size)| {
        let near = (0..COLUMNS * ROWS).map(|index| hex(index % COLUMNS, index / COLUMNS));
        let land = near.filter(|other| {
            let away = other.distance(*at);
            away > 1 && away <= 3 && towns.keys().all(|town| closer(*at, *town, *other))
        });
        json!({"owner": 1, "at": at, "population": size, "land": land.collect::<Vec<_>>()})
    });
    let world = json!({
        "map": {"columns": COLUMNS, "rows": ROWS, "tiles": placed},
        "city_center": {"food": 3}, "buildings": [],
        "settler": {"id": 1, "at": hex(2, 2)},
        "cities": cities.collect::<Vec<_>>()
    });
    let game = Session::new(serde_json::from_value(world).unwrap(), rules).unwrap();
    Country { game, kinds, towns }
}

fn closer(town: Hex, other: Hex, at: Hex) -> bool {
    let [mine, theirs] = [town, other].map(|town| (town.distance(at), town));
    mine <= theirs
}

fn portrait(capture: &Capture, place: &Projection, at: Hex, masked: &[Rect]) -> (Portrait, f32) {
    let center = place.center_of(at);
    let reach = place.radius * 0.8;
    let area = Rect::from_center_size(center, Vec2::splat(2.0 * reach));
    let mut shades = vec![0.0; BANDS * SHADES];
    let mut counts = [0.0; BANDS];
    let mut hidden = 0.0;
    let mut strokes = vec![0.0; BANDS * DIRECTIONS];
    let pixel = 1.0 / capture.pixels_per_point;
    let is_masked = |at: Pos2| masked.iter().any(|rect| rect.expand(1.0).contains(at));
    for (spot, color) in capture.within(area) {
        let spot = (spot.to_vec2() * pixel).to_pos2();
        if spot.distance(center) > reach {
            continue;
        }
        if is_masked(spot) {
            hidden += 1.0;
            continue;
        }
        let share = (spot.y - area.top()) / area.height();
        let band = ((share * BANDS as f32) as usize).min(BANDS - 1);
        let level = gray(color);
        let shade = level / 256.0 * SHADES as f32 - 0.5;
        let low = shade.floor();
        for (step, weight) in [(low, 1.0 - shade + low), (low + 1.0, shade - low)] {
            let step = step.clamp(0.0, SHADES as f32 - 1.0) as usize;
            shades[band * SHADES + step] += weight;
        }
        let step = |x: f32, y: f32| gray(capture.at(spot + vec2(x, y) * pixel));
        let slope = vec2(
            step(1.0, 0.0) - step(-1.0, 0.0),
            step(0.0, 1.0) - step(0.0, -1.0),
        );
        let turn = slope.angle().rem_euclid(PI) / PI * DIRECTIONS as f32;
        let direction = turn.round() as usize % DIRECTIONS;
        strokes[band * DIRECTIONS + direction] += slope.length() / 64.0;
        counts[band] += 1.0;
    }
    let hidden = hidden / (hidden + counts.iter().sum::<f32>());
    for (parts, each) in [(&mut shades, SHADES), (&mut strokes, DIRECTIONS)] {
        for (index, part) in parts.iter_mut().enumerate() {
            *part /= f32::max(counts[index / each], 1.0);
        }
    }
    shades.extend(strokes);
    (shades, hidden)
}

fn distance(one: &Portrait, other: &Portrait, spreads: &Portrait) -> f32 {
    let apart = one.iter().zip(other).zip(spreads);
    apart
        .map(|((a, b), spread)| (a - b) * (a - b) / spread)
        .sum()
}

fn typical<'a>(portraits: impl Iterator<Item = &'a Portrait> + Clone) -> Portrait {
    let count = portraits.clone().count() as f32;
    let mut mean = vec![0.0; BANDS * (SHADES + DIRECTIONS)];
    for portrait in portraits {
        for (sum, value) in mean.iter_mut().zip(portrait) {
            *sum += value / count;
        }
    }
    mean
}

fn spreads_within(kinds: &BTreeMap<&str, Vec<&Portrait>>) -> Portrait {
    let mut spreads = [0.0; BANDS * (SHADES + DIRECTIONS)];
    for portraits in kinds.values() {
        let mean = typical(portraits.iter().copied());
        for portrait in portraits {
            for (spread, (value, mean)) in spreads.iter_mut().zip(portrait.iter().zip(&mean)) {
                *spread += (value - mean) * (value - mean);
            }
        }
    }
    let steadiest = spreads.iter().sum::<f32>() / spreads.len() as f32 / 10.0;
    spreads.iter().map(|spread| spread + steadiest).collect()
}

fn misread(portraits: &[(String, Portrait)]) -> BTreeMap<(String, String), usize> {
    let mut kinds: BTreeMap<&str, Vec<&Portrait>> = BTreeMap::new();
    for (kind, portrait) in portraits {
        kinds.entry(kind).or_default().push(portrait);
    }
    let spreads = spreads_within(&kinds);
    let mut wrong = BTreeMap::new();
    for (kind, portrait) in portraits {
        let unlike = |(name, seen): (&&str, &Vec<&Portrait>)| {
            let others = seen.iter().filter(|other| !std::ptr::eq(**other, portrait));
            let mean = typical(others.copied());
            (distance(portrait, &mean, &spreads), name.to_string())
        };
        let read = kinds
            .iter()
            .map(unlike)
            .min_by(|(one, _), (other, _)| one.total_cmp(other))
            .unwrap()
            .1;
        if read != *kind {
            *wrong.entry((kind.clone(), read)).or_default() += 1;
        }
    }
    wrong
}

fn assert_told_apart(name: &str, portraits: &[(String, Portrait)]) {
    let mut copies: BTreeMap<&str, usize> = BTreeMap::new();
    for (kind, _) in portraits {
        *copies.entry(kind).or_default() += 1;
    }
    let wrong = misread(portraits);
    let share_right = |missed: usize, of: usize| 1.0 - missed as f32 / of as f32;
    let right = share_right(wrong.values().sum(), portraits.len());
    let (hardest, least) = copies
        .iter()
        .map(|(kind, copies)| {
            let missed = wrong.iter().filter(|((shown, _), _)| shown == kind);
            (
                kind,
                share_right(missed.map(|(_, count)| count).sum(), *copies),
            )
        })
        .min_by(|(_, one), (_, other)| one.total_cmp(other))
        .unwrap();
    let fewest = copies.values().min().unwrap();
    println!(
        "{name}: {} kinds, at least {fewest} of each, {:.1}% read right in gray, \
         hardest {hardest} with {:.0}%, misread {wrong:?}",
        copies.len(),
        right * 100.0,
        least * 100.0
    );
    assert!(*fewest >= 3 && right >= READ_RIGHT && least >= EACH_READ_RIGHT);
}

fn covered(table: &Table) -> Vec<Rect> {
    let place = table.app().projection();
    let marks = table.shapes().into_iter().filter_map(|(shape, clip)| {
        let is_mark = matches!(shape, Shape::Circle(_) | Shape::Rect(_) | Shape::Text(_));
        (is_mark && clip == place.area).then(|| shape.visual_bounding_rect())
    });
    let is_small = |rect: &Rect| rect.height() < place.radius;
    marks.filter(is_small).collect()
}

fn portraits(
    capture: &Capture,
    table: &Table,
    kinds: impl IntoIterator<Item = (Hex, String)>,
    hidden_at_most: f32,
) -> Vec<(String, Portrait)> {
    let place = table.app().projection();
    let masked = covered(table);
    let whole = |at: &Hex| {
        let bounds = Rect::from_points(&place.corners(*at));
        place.area.contains_rect(bounds) && !table.is_under_the_minimap(bounds)
    };
    let kinds = kinds.into_iter().filter(|(at, _)| whole(at));
    kinds
        .filter_map(|(at, kind)| {
            let (portrait, hidden) = portrait(capture, &place, at, &masked);
            (hidden <= hidden_at_most).then_some((kind, portrait))
        })
        .collect()
}

#[test]
#[ignore = "needs a graphics device and the window-check shell"]
fn real_window_tells_every_land_improvement_and_town_apart_in_gray() {
    let rules = with_improvements(SHIPPED_RULES, &[ADDED]);
    for (name, tiles) in [("land", lands()), ("works", works(&rules))] {
        let Country { game, kinds, towns } = country(&rules, &tiles);
        let Pair {
            mut stage,
            mut table,
            ..
        } = open_both_under(&rules, &format!("window-{name}"), &game, MONITOR_SCREEN);
        table.key(Key::V);
        for (zoom, level, radius) in [
            ("usual", 2, 37.0),
            ("small", 1, 26.0),
            ("smallest", 0, 18.0),
        ] {
            zoom_to(&mut table, level);
            assert_eq!(table.app().projection().radius.round(), radius);
            let capture = photograph(&stage, &format!("landscape-{name}-{zoom}"));
            let shown = portraits(&capture, &table, kinds.clone(), HIDDEN_AT_MOST);
            assert_told_apart(&format!("{name}, {zoom} zoom"), &shown);
            if zoom == "usual" {
                let sizes = towns
                    .iter()
                    .map(|(at, size)| (*at, format!("town of {size}")));
                let shown = portraits(&capture, &table, sizes, 1.0);
                assert_told_apart(&format!("towns among {name}"), &shown);
            }
        }
        assert!(stage.close_game(), "the game closed cleanly");
    }
}

#[test]
#[ignore = "needs a graphics device and the window-check shell"]
fn real_window_keeps_texts_readable_on_every_kind_of_land() {
    let mut tiles = lands();
    tiles.extend(works(SHIPPED_RULES));
    for tile in &mut tiles {
        tile["yields"] = json!({"food": 3, "production": 2, "gold": 1});
    }
    let Country { game, .. } = country(SHIPPED_RULES, &tiles);
    let Pair {
        mut stage,
        mut table,
        ..
    } = open_both_under(SHIPPED_RULES, "window-readable", &game, LAPTOP_SCREEN);
    table.key(Key::V);
    table.key(Key::Y);
    for level in 0..ZOOMS {
        zoom_to(&mut table, level);
        let capture = photograph(&stage, &format!("landscape-yields-{level}"));
        measure_contrast(&capture, &table);
    }
    assert!(stage.close_game(), "the game closed cleanly");
}

fn drawn(table: &Table) -> Arc<Mesh> {
    let landscape = landscape(table);
    assert!(landscape.vertices.len() > 1000);
    landscape
}

#[test]
fn a_landscape_kept_between_frames_equals_one_drawn_afresh() {
    let [early, late] = [10, 40].map(opening_at);
    let mut kept = opened("landscape-kept", &early, LAPTOP);
    let first = drawn(&kept);
    for key in [Key::Y, Key::Minus, Key::Y, Key::Equals] {
        kept.key(key);
    }
    assert!(
        drawn(&kept) == first,
        "zooming out and back changes nothing"
    );
    late.save(&kept.folder.join("quicksave.json")).unwrap();
    kept.key(Key::F9);
    let mut fresh = opened("landscape-fresh", &late, LAPTOP);
    for at in [hex(4, 4), hex(12, 3)] {
        for table in [&mut kept, &mut fresh] {
            table.point(Hands::Keyboard, at);
            table.key(Key::C);
        }
        assert!(drawn(&kept) == drawn(&fresh), "{at}");
    }
    assert!(drawn(&fresh) != first);
    assert_eq!(fresh.session().world().observe(), late.world().observe());
}
