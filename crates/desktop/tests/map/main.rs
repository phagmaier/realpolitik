mod finds;
mod improvements;
mod land;
mod landscape;
#[allow(dead_code)]
#[path = "../first_cities/measure.rs"]
mod measure;
mod minimap;
#[allow(dead_code)]
#[path = "../cities/names.rs"]
mod names;
mod real_window;
mod resources;
#[allow(dead_code)]
#[path = "../first_cities/table.rs"]
mod table;
#[allow(dead_code)]
#[path = "../first_cities/window.rs"]
mod window;
#[allow(dead_code)]
#[path = "../../../lab/tests/scale/world.rs"]
mod world;

use std::fs;
use std::path::PathBuf;
use std::sync::LazyLock;
use std::thread;

use desktop::{Projection, Selection};
use eframe::egui::epaint::CircleShape;
use eframe::egui::{Color32, Event, Key, Modifiers, Rect, Shape, Vec2, vec2};
use names::{longest_names, renamed};
use rivals::{Memory, Turn};
use serde_json::{Value, json};
use session::Session;
use sim::{
    ActorId, CityView, Hex, MapSize, Moves, Order, Unit, UnitDefinition, UnitId, UnitKind,
    WorldDefinition, Yields,
};
use table::{Hands, RULES, Table, fresh_folder, overlapping, settings_beside};
use window::Gesture;
use world::{Holdings, write_save};

const OPENING: &str = include_str!("../../../../scenarios/rival.json");
const HUMAN: ActorId = ActorId(1);
const RIVAL: ActorId = ActorId(2);
const LAPTOP: Vec2 = vec2(1128.0, 752.0);
const MONITOR: Vec2 = vec2(1920.0, 1080.0);
const HEX_WIDTH: f32 = 1.732_050_8;
const ROW_STEP: f32 = 1.5;
const HEXES_PAST_THE_EDGE: f32 = 2.0;
const ZOOMS: usize = 5;
const KEYS_FROM_LARGEST_TO_SMALLEST: usize = 9;
const USUAL: f32 = 36.0;
const SMALLEST_TEXT: f32 = 13.0;
const UNIT_EDGE: f32 = 1.5;
const PLACED: Color32 = Color32::from_rgb(0xf4, 0xb9, 0x1f);

fn opening_at(round: u32) -> Session {
    let scenario: Value = serde_json::from_str(OPENING).unwrap();
    let world: WorldDefinition = serde_json::from_value(scenario["world"].clone()).unwrap();
    played(Session::new(world, RULES).unwrap(), round)
}

fn played(mut game: Session, round: u32) -> Session {
    let book = game.world().rulebook().clone();
    let mut memory = Memory::default();
    while game.world().round() < round {
        let mut turn = Turn::new(&mut memory);
        loop {
            let decision = turn.next(&game.world().observe(), &book);
            game.play(HUMAN, &decision.order).unwrap();
            if decision.order == Order::EndTurn {
                break;
            }
        }
    }
    game
}

static FULL_SIZE: LazyLock<PathBuf> = LazyLock::new(|| {
    let folder = fresh_folder("full-size-world");
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("world.json");
    write_save(&path, &Holdings::first_cities());
    path
});

fn full_size() -> Session {
    Session::load(&FULL_SIZE, RULES).unwrap()
}

fn crowded(name: &str) -> Session {
    let own = [3, 7, 11, 15].map(|column| Hex { column, row: 5 });
    let foreign = [19, 23, 27].map(|column| Hex { column, row: 5 });
    let everything =
        json!({"food": 12, "production": 11, "gold": 13, "science": 10, "culture": 14});
    let three = json!({"food": 9, "production": 8, "gold": 7});
    let size = (40, 24);
    let tiles = (0..size.0 * size.1).map(|index| {
        let (column, row) = (index % size.0, index / size.0);
        let yields = if row % 2 == 0 { &everything } else { &three };
        json!({"at": {"column": column, "row": row}, "yields": yields})
    });
    let mut world: WorldDefinition = serde_json::from_value(json!({
        "map": {"columns": size.0, "rows": size.1, "tiles": tiles.collect::<Vec<_>>()},
        "city_center": {"food": 3, "production": 2}, "buildings": [],
        "rivals": [{"actor": RIVAL}],
        "settler": {"id": 1, "at": own[0]}
    }))
    .unwrap();
    let unit = |owner, id, kind, at| UnitDefinition {
        id: UnitId(id),
        owner,
        kind,
        at,
    };
    let settlers = own[1..].iter().zip(2..);
    world.units = settlers
        .map(|(&at, id)| unit(HUMAN, id, UnitKind::Settler, at))
        .collect();
    for (at, id) in foreign.into_iter().zip(1..) {
        world.units.push(unit(RIVAL, id, UnitKind::Settler, at));
        let beside = Hex {
            column: at.column + 1,
            ..at
        };
        world
            .units
            .push(unit(HUMAN, id + 10, UnitKind::Scout, beside));
    }
    let mut game = Session::new(world, RULES).unwrap();
    for (actor, settlers) in [(HUMAN, own.len()), (RIVAL, foreign.len())] {
        for settler in (1..).map(UnitId).take(settlers) {
            game.play(actor, &Order::FoundCity { settler }).unwrap();
        }
        game.play(actor, &Order::EndTurn).unwrap();
    }
    renamed(&game, name)
}

fn opened(name: &str, game: &Session, size: Vec2) -> Table {
    let folder = fresh_folder(name);
    fs::create_dir_all(&folder).unwrap();
    game.save(&folder.join("quicksave.json")).unwrap();
    let mut table = Table::open(folder, size);
    table.key(Key::F9);
    assert_eq!(table.app().view().observation, game.world().observe());
    table
}

fn hop(table: &mut Table, modifiers: Modifiers, key: Key) {
    table.gesture(Gesture::Key(modifiers, key));
    table.harness.step();
}

fn size_of(table: &Table) -> MapSize {
    table.app().view().observation.map.size
}

fn hold(table: &mut Table, key: Key, times: u16) {
    if times == 0 {
        return;
    }
    let event = |pressed| Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    for _ in 0..times {
        table.harness.event(event(true));
    }
    table.harness.event(event(false));
    table.harness.step();
}

fn go_to(table: &mut Table, hex: Hex) {
    let at = table.app().cursor();
    hold(table, Key::ArrowUp, at.row.saturating_sub(hex.row));
    hold(table, Key::ArrowDown, hex.row.saturating_sub(at.row));
    hold(table, Key::ArrowLeft, at.column.saturating_sub(hex.column));
    hold(table, Key::ArrowRight, hex.column.saturating_sub(at.column));
    assert_eq!(table.app().cursor(), hex);
}

fn zoom_to(table: &mut Table, level: usize) {
    for _ in 0..KEYS_FROM_LARGEST_TO_SMALLEST {
        hop(table, Modifiers::NONE, Key::Minus);
    }
    let smallest = table.app().projection().radius;
    let step = if smallest < USUAL / 1.5 { 2 } else { 1 };
    for _ in 0..level * step {
        hop(table, Modifiers::NONE, Key::Equals);
    }
}

fn land(place: &Projection, size: MapSize) -> Rect {
    let (columns, rows) = (size.columns.get(), size.rows.get());
    let first = place.center_of(Hex { column: 0, row: 0 });
    let right = place.center_of(Hex {
        column: columns - 1,
        row: 1,
    });
    let last = place.center_of(Hex {
        column: 0,
        row: rows - 1,
    });
    let half = HEX_WIDTH / 2.0 * place.radius;
    Rect::from_x_y_ranges(
        first.x - half..=right.x + half,
        first.y - place.radius..=last.y + place.radius,
    )
}

fn room(place: &Projection, size: MapSize) -> Rect {
    land(place, size).expand2(vec2(HEX_WIDTH, ROW_STEP) * HEXES_PAST_THE_EDGE * place.radius)
}

fn assert_on_the_map(table: &Table, context: &str) {
    let place = table.app().projection();
    let room = room(&place, size_of(table)).expand(0.1);
    let area = place.area;
    assert!(
        room.contains_rect(area),
        "{context}: {area:?} leaves {room:?}"
    );
}

fn assert_filled(table: &Table, context: &str) {
    let place = table.app().projection();
    let land = land(&place, size_of(table)).expand(0.1);
    let area = place.area;
    let across = land.width() < area.width() || land.x_range().contains_range(area.x_range());
    let down = land.height() < area.height() || land.y_range().contains_range(area.y_range());
    assert!(across && down, "{context}: {area:?} leaves {land:?}");
}

trait Spans {
    fn contains_range(&self, other: Self) -> bool;
}

impl Spans for eframe::egui::Rangef {
    fn contains_range(&self, other: Self) -> bool {
        self.contains(other.min) && self.contains(other.max)
    }
}

fn assert_readable(table: &Table, context: &str) -> usize {
    let area = table.app().projection().area;
    let mut texts = table.painted();
    texts.retain(|(_, rect)| rect.intersects(area));
    assert_eq!(overlapping(&texts), None, "{context}");
    let smallest = table.smallest_text();
    assert!(smallest >= SMALLEST_TEXT, "{context}: {smallest} points");
    texts.len()
}

#[derive(Clone, Copy, Debug)]
enum Looking {
    AtTheLand,
    AtYields,
    AtACity,
    ForARoute,
}

const LOOKS: [Looking; 4] = [
    Looking::AtTheLand,
    Looking::AtYields,
    Looking::AtACity,
    Looking::ForARoute,
];

fn look(table: &mut Table, looking: Looking) {
    let observation = table.app().view().observation.clone();
    match looking {
        Looking::AtTheLand => {}
        Looking::AtYields => hop(table, Modifiers::NONE, Key::Y),
        Looking::AtACity => {
            let city = &observation.cities[observation.cities.len() / 2];
            table.select(Hands::Keyboard, city.at, Selection::City(city.city));
        }
        Looking::ForARoute => {
            let mut units = observation.map.units.iter();
            let unit = units.find(|unit| unit.movement > Moves::ZERO).unwrap();
            table.select(Hands::Keyboard, unit.at, Selection::Unit(unit.id));
            hop(table, Modifiers::NONE, Key::Y);
        }
    }
}

fn every(step: u16, count: u16) -> Vec<u16> {
    let mut stops: Vec<_> = (0..count).step_by(step.into()).collect();
    if stops.last() != Some(&(count - 1)) {
        stops.push(count - 1);
    }
    stops
}

fn tour(table: &mut Table, step: u16, mut visit: impl FnMut(&mut Table, Hex)) {
    let size = size_of(table);
    let mut columns = every(step, size.columns.get());
    for row in every(step, size.rows.get()) {
        for &column in &columns {
            let hex = Hex { column, row };
            go_to(table, hex);
            hop(table, Modifiers::NONE, Key::C);
            visit(table, hex);
        }
        columns.reverse();
    }
}

struct Reading {
    radius: f32,
    views: usize,
    texts: usize,
}

fn read_from_everywhere(
    name: &str,
    game: &Session,
    step: u16,
    level: usize,
    looking: Looking,
) -> Reading {
    let mut table = opened(&format!("{name}-{level}-{looking:?}"), game, LAPTOP);
    zoom_to(&mut table, level);
    look(&mut table, looking);
    let mut reading = Reading {
        radius: table.app().projection().radius,
        views: 0,
        texts: 0,
    };
    let radius = reading.radius;
    tour(&mut table, step, |table, at| {
        let context = format!("{name}, radius {radius}, {looking:?}, {at}");
        assert_on_the_map(table, &context);
        assert_filled(table, &context);
        reading.texts += assert_readable(table, &context);
        reading.views += 1;
    });
    reading
}

fn read_everywhere(name: &str, game: &Session, step: u16) {
    thread::scope(|scope| {
        let levels = (0..ZOOMS).map(|level| {
            LOOKS.map(|looking| {
                scope.spawn(move || read_from_everywhere(name, game, step, level, looking))
            })
        });
        let levels: Vec<_> = levels.collect();
        for looks in levels {
            let looks = looks.map(|worker| worker.join().unwrap());
            let radius = looks[0].radius;
            let views: usize = looks.iter().map(|reading| reading.views).sum();
            let texts: usize = looks.iter().map(|reading| reading.texts).sum();
            println!("{name}: radius {radius:.1}, {views} views, {texts} texts, none touching");
        }
    });
}

#[test]
fn the_opening_reads_from_every_hex_at_every_zoom() {
    read_everywhere("opening", &opening_at(40), 1);
}

#[test]
fn a_full_size_world_reads_from_everywhere_at_every_zoom() {
    read_everywhere("full-size", &full_size(), 8);
}

#[test]
#[ignore = "takes about five minutes on 16 cores"]
fn a_full_size_world_reads_from_every_hex_at_every_zoom() {
    read_everywhere("full-size-every-hex", &full_size(), 1);
}

#[test]
fn crowded_cities_on_rich_land_read_at_every_zoom() {
    read_everywhere("crowded", &crowded("crowded-save"), 5);
}

#[test]
fn crowded_names_give_way_only_where_they_would_touch() {
    let game = crowded("crowded-names-save");
    let mut table = opened("crowded-names", &game, MONITOR);
    let seen = game.world().observe();
    let long: Vec<_> = longest_names().take(7).collect();
    let mut shown = Vec::new();
    for level in 0..ZOOMS {
        zoom_to(&mut table, level);
        go_to(&mut table, Hex { column: 14, row: 5 });
        hop(&mut table, Modifiers::NONE, Key::C);
        let texts = table.map_texts();
        let names = texts.iter().filter(|(text, _)| long.contains(text)).count();
        for city in &seen.cities {
            let at = table.app().projection().center_of(city.at);
            let size = city.population.to_string();
            let near = |rect: &Rect| rect.distance_to_pos(at) < 80.0;
            let citizens = texts.iter().any(|(text, rect)| *text == size && near(rect));
            let in_view = table.app().projection().area.shrink(80.0).contains(at);
            assert!(citizens || !in_view, "{} at level {level}", city.name);
        }
        shown.push(names);
    }
    println!("names of seven crowded cities by zoom: {shown:?}");
    assert!(shown[0] >= 4, "{shown:?}");
    assert_eq!(shown[1], 7, "{shown:?}");
}

fn corners(size: MapSize) -> [Hex; 4] {
    [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(right, down)| Hex {
        column: right * (size.columns.get() - 1),
        row: down * (size.rows.get() - 1),
    })
}

fn push_past_every_corner(table: &mut Table, context: &str) {
    for corner in corners(size_of(table)) {
        let context = format!("{context} at {corner}");
        go_to(table, corner);
        let across = [Key::ArrowLeft, Key::ArrowRight][usize::from(corner.column > 0)];
        let down = [Key::ArrowUp, Key::ArrowDown][usize::from(corner.row > 0)];
        for key in [across, down].repeat(8) {
            hop(table, Modifiers::SHIFT, key);
            assert_on_the_map(table, &context);
        }
        let place = table.app().projection();
        let room = room(&place, size_of(table));
        let gap = if corner.row > 0 {
            room.bottom() - place.area.bottom()
        } else {
            place.area.top() - room.top()
        };
        assert!(gap.abs() < 0.1, "{context}: {gap} short of the limit");
        for zoom in [Key::Minus, Key::Equals] {
            hop(table, Modifiers::NONE, zoom);
            assert_on_the_map(table, &format!("{context} after {zoom:?}"));
        }
    }
}

#[test]
fn scrolling_and_zooming_stop_two_hexes_past_the_edge() {
    let worlds = [("small", opening_at(2)), ("large", full_size())];
    thread::scope(|scope| {
        for (world, game) in &worlds {
            for (window, size) in [("laptop", LAPTOP), ("monitor", MONITOR)] {
                for level in 0..ZOOMS {
                    scope.spawn(move || {
                        let name = format!("scroll-{world}-{window}-{level}");
                        let mut table = opened(&name, game, size);
                        zoom_to(&mut table, level);
                        push_past_every_corner(&mut table, &name);
                    });
                }
            }
        }
    });
}

#[test]
fn a_game_opens_with_the_map_filling_the_view() {
    for (window, size) in [("laptop", LAPTOP), ("monitor", MONITOR)] {
        let small = Table::open(fresh_folder(&format!("opens-small-{window}")), size);
        assert_filled(&small, window);
        let radius = small.app().projection().radius;
        assert!(radius > USUAL, "{window}: {radius}");
        let mut large = opened(&format!("opens-large-{window}"), &full_size(), size);
        assert_filled(&large, window);
        assert_eq!(large.app().projection().radius, USUAL, "{window}");
        hop(&mut large, Modifiers::NONE, Key::Plus);
        let closer = large.app().projection().radius;
        large.key(Key::F9);
        assert_eq!(large.app().projection().radius, closer, "{window}");
    }
}

fn groups(yields: Yields) -> Vec<String> {
    let Yields {
        food,
        production,
        gold,
        science,
        culture,
    } = yields;
    let mut groups = vec![food, production, gold, science, culture];
    groups.retain(|&count| count > 0);
    groups.iter().map(u32::to_string).collect()
}

fn hexes_in_view(table: &Table) -> Vec<Hex> {
    let place = table.app().projection();
    let whole = place.area.shrink(place.radius);
    let known = table.app().view().observation.map.tiles.keys();
    let shown = known.filter(|&&hex| {
        let bounds = Rect::from_points(&place.corners(hex));
        whole.contains(bounds.center()) && !table.is_under_the_minimap(bounds)
    });
    shown.copied().collect()
}

fn yield_row(place: &Projection, hex: Hex, height: f32) -> Rect {
    let middle = place.center_of(hex) - vec2(0.0, 0.44 * place.radius);
    Rect::from_center_size(middle, vec2(HEX_WIDTH, height) * place.radius)
}

fn small_marks(shapes: Vec<(Shape, Rect)>, largest: f32) -> Vec<Rect> {
    let shapes = shapes.into_iter().map(|(shape, _)| shape);
    let marks = shapes.filter(|shape| !matches!(shape, Shape::Text(_) | Shape::Rect(_)));
    marks
        .map(|shape| shape.visual_bounding_rect())
        .filter(|mark| mark.width() < largest && mark.height() < largest)
        .collect()
}

#[test]
fn yields_are_figures_up_close_and_symbols_from_afar() {
    let game = full_size();
    let mut table = opened("yields", &game, LAPTOP);
    table.key(Key::V);
    let seen = game.world().observe();
    table.key(Key::Y);
    for level in 0..ZOOMS {
        zoom_to(&mut table, level);
        let among_cities = Hex {
            column: 24,
            row: 18,
        };
        go_to(&mut table, among_cities);
        hop(&mut table, Modifiers::NONE, Key::C);
        let place = table.app().projection();
        let texts = table.painted();
        let marks = small_marks(table.shapes(), place.radius);
        let mut compared = 0;
        let mut symbols = 0;
        for hex in hexes_in_view(&table) {
            let tile = &seen.map.tiles[&hex];
            let is_center = seen.cities.iter().any(|city| city.at == hex);
            if is_center || tile.foreign_city.is_some() {
                continue;
            }
            let row = yield_row(&place, hex, 0.3);
            let mut figures: Vec<_> = texts
                .iter()
                .filter(|(_, rect)| row.contains(rect.center()))
                .collect();
            figures.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
            let figures: Vec<_> = figures.into_iter().map(|(text, _)| text.clone()).collect();
            let expected = groups(tile.tile.yields);
            if place.radius >= USUAL {
                assert_eq!(figures, expected, "{hex} at radius {}", place.radius);
            } else {
                let is_text = |text: &String| text.parse::<u32>().is_ok();
                assert!(!figures.iter().any(is_text), "{hex}: {figures:?}");
                let around = yield_row(&place, hex, 0.9);
                let pips = marks.iter().filter(|mark| around.contains(mark.center()));
                let plate = |rect: &Rect| rect.expand(6.0).intersects(around);
                let hidden = texts.iter().any(|(_, rect)| plate(rect));
                let (pips, wanted) = (pips.count(), expected.len());
                let context = format!("{hex} at radius {}: {pips} of {wanted}", place.radius);
                assert!(hidden || pips >= wanted, "{context}");
                symbols += usize::from(!hidden && wanted > 0);
            }
            compared += 1;
        }
        println!(
            "radius {:.1}: {compared} hexes, {symbols} by symbol",
            place.radius
        );
        assert!(compared > 20);
        assert_eq!(symbols > 20, place.radius < USUAL);
    }
}

fn worked_away_from_the_banner(city: &CityView) -> impl Iterator<Item = Hex> {
    let worked = city.worked_tiles.iter().copied();
    worked.filter(|tile| tile.row.abs_diff(city.at.row) >= 2)
}

fn is_square(rect: Rect) -> bool {
    (rect.width() - rect.height()).abs() < 0.1
}

#[test]
fn a_placed_citizen_stands_clear_of_the_yields_above_it() {
    let mut game = full_size();
    let city = game.world().observe().cities[5].clone();
    let tile = worked_away_from_the_banner(&city).next().unwrap();
    game.play(
        HUMAN,
        &Order::LockCitizen {
            city: city.city,
            tile,
        },
    )
    .unwrap();
    let mut table = opened("citizens", &game, LAPTOP);
    table.select(Hands::Keyboard, city.at, Selection::City(city.city));
    for level in 0..ZOOMS {
        zoom_to(&mut table, level);
        hop(&mut table, Modifiers::NONE, Key::C);
        let place = table.app().projection();
        let shapes = table.shapes();
        let placed: Vec<_> = shapes
            .iter()
            .filter_map(|(shape, _)| match shape {
                Shape::Rect(square) if square.fill == PLACED && is_square(square.rect) => {
                    Some(square.rect.expand(square.stroke.width / 2.0))
                }
                _ => None,
            })
            .collect();
        assert_eq!(placed.len(), 1, "level {level}");
        let placed = placed[0];
        assert!(placed.distance_to_pos(place.center_of(tile)) < place.radius);
        let texts = table.painted();
        let mut under = texts
            .iter()
            .filter(|(_, rect)| rect.shrink(0.5).intersects(placed));
        assert_eq!(under.next(), None, "level {level}");
        let row = yield_row(&place, tile, 0.3);
        let half_a_digit = SMALLEST_TEXT * 0.36;
        let figures = texts.iter().map(|(_, rect)| rect.center());
        let figures = figures
            .filter(|&at| row.contains(at))
            .map(|at| at.y + half_a_digit);
        let pips = small_marks(table.shapes(), place.radius).into_iter();
        let pips = pips
            .filter(|mark| row.contains(mark.center()))
            .map(|mark| mark.bottom());
        let lowest = figures.chain(pips).fold(f32::NEG_INFINITY, f32::max);
        let gap = placed.top() - lowest;
        println!(
            "radius {:.1}: {gap:.1} points below the yields",
            place.radius
        );
        assert!(gap.is_finite() && gap >= 1.0, "level {level}: {gap}");
    }
}

#[test]
fn alerts_step_aside_for_the_cursor() {
    let folder = fresh_folder("alerts-aside");
    fs::create_dir_all(&folder).unwrap();
    opening_at(2).save(&folder.join("quicksave.json")).unwrap();
    fs::write(settings_beside(&folder), "{").unwrap();
    let mut table = Table::open(folder, LAPTOP);
    let buttons = table.buttons().into_iter();
    let mut alerts = buttons.filter(|(name, _)| name.starts_with("Your settings could not"));
    let (alert, _) = alerts.next().unwrap();
    let size = size_of(&table);
    for column in 0..size.columns.get() {
        for row in [0, 1] {
            let hex = Hex { column, row };
            go_to(&mut table, hex);
            table.key(Key::C);
            let place = table.app().projection();
            let bounds = Rect::from_points(&place.corners(hex));
            let button = table.button(&alert);
            assert!(place.area.contains_rect(button), "{hex}: {button}");
            assert!(!button.intersects(bounds), "{hex} is under the alert");
        }
    }
}

fn is_hidden(mark: Rect, token: &CircleShape) -> bool {
    token.center.distance(mark.center()) < token.radius
}

fn hidden_by_units(table: &mut Table, units: &[Unit]) -> (usize, Vec<Hex>) {
    let mut raised = 0;
    let mut hidden = Vec::new();
    for unit in units {
        go_to(table, unit.at);
        hop(table, Modifiers::NONE, Key::C);
        let place = table.app().projection();
        let hex = Rect::from_points(&place.corners(unit.at));
        let mut shapes = table.shapes();
        let tokens = shapes.iter().enumerate();
        let mut tokens = tokens.filter_map(|(index, (shape, _))| match shape {
            Shape::Circle(circle) if circle.stroke.width == UNIT_EDGE => Some((index, *circle)),
            _ => None,
        });
        let (index, token) = tokens.find(|(_, it)| hex.contains(it.center)).unwrap();
        shapes.truncate(index);
        raised += usize::from(token.center.y < place.center_of(unit.at).y);
        let row = yield_row(&place, unit.at, 0.3);
        let texts = table.painted().into_iter();
        let digits = texts.map(|(_, rect)| rect);
        let symbols = small_marks(shapes, place.radius);
        let mut marks = digits.chain(symbols);
        if marks.any(|mark| row.contains(mark.center()) && is_hidden(mark, &token)) {
            hidden.push(unit.at);
        }
    }
    (raised, hidden)
}

#[test]
fn units_beside_a_city_leave_the_yields_readable() {
    let game = crowded("units-crowded-save");
    let units = game.world().observe().map.units;
    let mut table = opened("units-crowded", &game, LAPTOP);
    table.key(Key::Y);
    for level in 0..ZOOMS {
        zoom_to(&mut table, level);
        let (raised, hidden) = hidden_by_units(&mut table, &units);
        let radius = table.app().projection().radius;
        println!("radius {radius:.1}: {raised} units stand clear of a banner");
        assert_eq!(raised > 0, level < 4);
        assert_eq!(hidden, [], "yields under a unit at radius {radius}");
    }
}
