use std::fs;
use std::sync::Arc;

use desktop::{Command, Selection};
use eframe::egui::{Color32, Key, Mesh, Pos2, Rect, Shape, vec2};
use serde_json::{Value, json};
use session::Session;
use sim::{Hex, Improvement, Order, UnitId};

use crate::real_window::gray;
use crate::table::{Hands, RULES, Table, fresh_folder};
use crate::window::Capture;
use crate::{LAPTOP, SMALLEST_TEXT};

pub(crate) const ADDED: &str = "orchard_terrace";
const WORKER: UnitId = UnitId(2);
const WORKED: Hex = hex(4, 3);
const FARM: Hex = hex(2, 1);
const MINE: Hex = hex(3, 1);
const TERRACE: Hex = hex(4, 1);
const DARK: f32 = 120.0;
const DISC: f32 = 0.18 * 1.35;

const fn hex(column: u16, row: u16) -> Hex {
    Hex { column, row }
}

fn rules_with(names: &[&str]) -> String {
    with_improvements(RULES, names)
}

pub(crate) fn with_improvements(rules: &str, names: &[&str]) -> String {
    let mut rules: Value = serde_json::from_str(rules).unwrap();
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
    hillside_with(rules, Some(ADDED), road)
}

fn hillside_with(rules: &str, terrace: Option<&str>, road: Option<&str>) -> Session {
    let tiles = (0..9 * 5).map(|index| {
        let at = hex(index % 9, index / 9);
        let improvement = match at {
            FARM => Some("farm"),
            MINE => Some("mine"),
            TERRACE => terrace,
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
    seated(name, rules, &hillside(rules, road))
}

fn seated(name: &str, rules: &str, game: &Session) -> Table {
    let folder = fresh_folder(name);
    fs::create_dir_all(&folder).unwrap();
    game.save(&folder.join("quicksave.json")).unwrap();
    let mut table = Table::open_under(rules, folder, LAPTOP);
    table.key(Key::F9);
    assert_eq!(table.app().view().observation, game.world().observe());
    table
}

pub(crate) fn discs_on(table: &Table, at: Hex) -> Vec<Rect> {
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
    discs.collect()
}

pub(crate) fn disc_on(table: &Table, at: Hex) -> Rect {
    let discs = discs_on(table, at);
    assert_eq!(discs.len(), 1, "one ringed mark on {at}");
    discs[0]
}

pub(crate) fn symbol_on(table: &Table, at: Hex) -> Vec<Vec<[i32; 2]>> {
    let disc = disc_on(table, at);
    let away = |point: Pos2| {
        let away = ((point - disc.center()) * 10.0).round();
        [away.x as i32, away.y as i32]
    };
    let marks = table.shapes().into_iter().filter_map(|(shape, _)| {
        let bounds = shape.visual_bounding_rect();
        let points = match shape {
            Shape::Path(path) => path.points.into_iter().map(away).collect(),
            Shape::Circle(circle) if circle.radius < disc.width() * 0.45 => {
                vec![
                    away(circle.center),
                    [(circle.radius * 10.0).round() as i32; 2],
                ]
            }
            _ => return None,
        };
        disc.contains_rect(bounds).then_some(points)
    });
    marks.collect()
}

pub(crate) fn landscape(table: &Table) -> Arc<Mesh> {
    let area = table.app().projection().area;
    let shapes = table.shapes().into_iter();
    let mut meshes = shapes.filter_map(|(shape, clip)| match shape {
        Shape::Mesh(mesh) if clip.contains_rect(area) => Some(mesh),
        _ => None,
    });
    let landscape = meshes.next().unwrap();
    assert!(meshes.next().is_none(), "one mesh for the whole landscape");
    landscape
}

fn drawn_on(table: &Table, at: Hex) -> Vec<([i32; 2], Color32)> {
    let place = table.app().projection();
    let center = place.center_of(at);
    let landscape = landscape(table);
    let vertices = landscape.vertices.iter().map(|vertex| {
        let away = vertex.pos - center;
        (away, vertex.color)
    });
    let near = vertices.filter(|(away, _)| away.length() < 0.6 * place.radius);
    near.map(|(away, color)| ([(away.x * 10.0) as i32, (away.y * 10.0) as i32], color))
        .collect()
}

#[test]
fn an_improvement_without_a_drawing_of_its_own_gets_the_default_one() {
    let names = [ADDED, "salt_pans"];
    let rules = rules_with(&names);
    let drawn = |improvement: Option<&str>| {
        let name = improvement.unwrap_or("none");
        let game = hillside_with(&rules, improvement, None);
        drawn_on(&seated(&format!("drawn-{name}"), &rules, &game), TERRACE)
    };
    let default = drawn(Some(ADDED));
    assert_eq!(default, drawn(Some("salt_pans")));
    for other in [None, Some("farm"), Some("mine")] {
        assert_ne!(default, drawn(other), "{other:?}");
    }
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
