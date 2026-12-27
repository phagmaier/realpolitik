#[allow(dead_code)]
#[path = "../../../lab/tests/common/closed_pass.rs"]
mod closed_pass;
#[allow(dead_code)]
#[path = "../first_cities/measure.rs"]
mod measure;
mod real_window;
#[allow(dead_code)]
#[path = "../first_cities/table.rs"]
mod table;
#[allow(dead_code)]
#[path = "../first_cities/window.rs"]
mod window;

use std::fs;
use std::sync::Arc;

use closed_pass::{A, B, HIDDEN};
use desktop::Selection;
use eframe::egui::{Color32, Key, Mesh, Modifiers, Pos2, Rect, Shape, Vec2, vec2};
use serde_json::{Value, json};
use session::Session;
use sim::{Hex, Order, UnitId};
use table::{Hands, RULES, Table, fresh_folder, overlapping};
use window::Gesture;

const LAPTOP: Vec2 = vec2(1128.0, 752.0);
const MONITOR: Vec2 = vec2(1920.0, 1080.0);
const BOTH: [Hands; 2] = [Hands::Pointer, Hands::Keyboard];
const HOME: Hex = hex(2, 2);
const FAR: Hex = hex(8, 2);
const PASS: Hex = hex(5, 2);
const SMALLEST_TEXT: f32 = 13.0;
const STRAY: f32 = 0.45;
const ROAD: Color32 = Color32::from_rgb(0xf8, 0xf1, 0xdc);

const fn hex(column: u16, row: u16) -> Hex {
    Hex { column, row }
}

fn seated(name: &str, game: &Session, size: Vec2) -> Table {
    let folder = fresh_folder(name);
    fs::create_dir_all(&folder).unwrap();
    let mut table = Table::open(folder, size);
    load(&mut table, game);
    table
}

fn load(table: &mut Table, game: &Session) {
    game.save(&table.folder.join("quicksave.json")).unwrap();
    table.key(Key::F9);
    assert_eq!(table.app().view().observation, game.world().observe());
}

fn save(table: &mut Table) -> Session {
    table.key(Key::F5);
    Session::load(&table.folder.join("quicksave.json"), RULES).unwrap()
}

fn show_connections(table: &mut Table, hands: Hands) {
    match hands {
        Hands::Pointer => table.push("Connections"),
        Hands::Keyboard => table.key(Key::N),
    };
}

fn details(table: &Table) -> Rect {
    let screen = table.harness.ctx.content_rect();
    let next = table.painted().into_iter().rev();
    let below = next
        .filter(|(text, _)| text.ends_with(" waiting.") || text == "Enter does the same.")
        .map(|(_, rect)| rect.top() - 60.0);
    screen
        .with_min_x(screen.right() - 320.0)
        .with_max_y(below.fold(screen.bottom(), f32::min))
}

#[track_caller]
fn assert_shows(table: &Table, expected: &[&str]) {
    let shown = table.painted();
    let area = details(table);
    for text in expected {
        let found = shown.iter().find(|(shown, _)| shown == text);
        let Some((_, rect)) = found else {
            panic!("{text:?} is not in {shown:#?}")
        };
        assert!(area.contains_rect(*rect), "{text:?} is at {rect}");
    }
}

struct Names {
    home: String,
    far: String,
}

impl Names {
    fn of(game: &Session) -> Self {
        let name = |city| game.world().inspect_city(city).unwrap().name;
        Self {
            home: name(A),
            far: name(B),
        }
    }

    fn log_entries(&self) -> [String; 2] {
        [
            format!(
                "{} is cut off from the capital: no passage through Phoenicia",
                self.far
            ),
            format!("{} is connected to the capital", self.far),
        ]
    }
}

fn logged(table: &mut Table, hands: Hands, entry: &str) -> usize {
    match hands {
        Hands::Pointer => table.push("Log"),
        Hands::Keyboard => table.key(Key::L),
    };
    let found = table
        .buttons()
        .into_iter()
        .filter(|(name, _)| name == entry);
    let count = found.count();
    table.key(Key::Escape);
    count
}

fn way_between(table: &Table, ends: [Hex; 2]) -> Vec<Vec<Pos2>> {
    let place = table.app().projection();
    let [from, to] = ends.map(|at| place.center_of(at));
    let edge = from.lerp(to, 0.5);
    let reach = STRAY * place.radius;
    let lines = table
        .shapes()
        .into_iter()
        .filter_map(|(shape, _)| match shape {
            Shape::Path(path) if !path.closed && path.points.len() > 1 => Some(path.points),
            _ => None,
        });
    let lines: Vec<_> = lines.collect();
    let between = |start: Pos2, end: Pos2| {
        let joins = move |[first, last]: [Pos2; 2]| {
            first.distance(start) < reach && last.distance(end) < reach
        };
        let turned = lines.iter().filter_map(move |line| {
            let mut points = line.clone();
            let ends = [points[0], points[points.len() - 1]];
            if joins([ends[1], ends[0]]) {
                points.reverse();
            } else if !joins(ends) {
                return None;
            }
            Some(points)
        });
        turned.collect::<Vec<_>>()
    };
    let halves = between(from, edge).into_iter().zip(between(edge, to));
    let halves = halves.map(|(near, far)| [near, far].concat());
    between(from, to).into_iter().chain(halves).collect()
}

fn along(way: &[Pos2], share: f32) -> Pos2 {
    let lengths = way.array_windows().map(|[from, to]| from.distance(*to));
    let mut left = lengths.sum::<f32>() * share;
    for [from, to] in way.array_windows() {
        let length = from.distance(*to);
        if left <= length {
            return from.lerp(*to, left / length);
        }
        left -= length;
    }
    way[way.len() - 1]
}

fn is_paved(landscape: &Mesh, at: Pos2) -> bool {
    let side = |a: Pos2, b: Pos2| (b - a).rot90().dot(at - a);
    landscape.triangles().any(|corners| {
        let [a, b, c] = corners.map(|index| landscape.vertices[index as usize]);
        let sides = [side(a.pos, b.pos), side(b.pos, c.pos), side(c.pos, a.pos)];
        let is_inside =
            sides.iter().all(|&side| side >= 0.0) || sides.iter().all(|&side| side <= 0.0);
        is_inside && [a, b, c].iter().all(|vertex| vertex.color == ROAD)
    })
}

fn landscape(table: &Table) -> Arc<Mesh> {
    let area = table.app().projection().area;
    let shapes = table.shapes().into_iter();
    let mut meshes = shapes.filter_map(|(shape, clip)| match shape {
        Shape::Mesh(mesh) if clip.contains_rect(area) => Some(mesh),
        _ => None,
    });
    meshes.next().unwrap()
}

fn blocks(table: &Table, places: &[Pos2]) -> Vec<Color32> {
    let reach = STRAY * table.app().projection().radius;
    let shapes = table.shapes().into_iter();
    let marks = shapes.filter_map(|(shape, _)| match shape {
        Shape::Circle(mark) if mark.stroke.width > 0.0 => Some(mark),
        _ => None,
    });
    let marks = marks.filter(|mark| places.iter().any(|at| at.distance(mark.center) < reach));
    marks.map(|mark| mark.fill).collect()
}

fn read_the_network(table: &mut Table, hands: Hands, city: &[&str], link: &[&str]) {
    show_connections(table, hands);
    table.select(hands, FAR, Selection::City(B));
    assert_shows(table, city);
    table.point(hands, PASS);
    assert_shows(table, link);
    table.key(Key::Escape);
    show_connections(table, hands);
}

fn walk_the_closed_pass(hands: Hands) {
    let scenario = closed_pass::fixture();
    let steps = scenario["steps"].as_array().unwrap();
    let mut orders = steps.iter().filter_map(|step| step.get("order"));
    let mut lab = closed_pass::opened(&scenario["world"]);
    let mut table = seated(&format!("closed-pass-{hands:?}"), &lab, LAPTOP);
    let names = Names::of(&lab);
    let Names { home, far } = &names;
    let connected = format!("Connected to {home}: +4 gold");
    let over_the_pass = [
        connected.as_str(),
        "Its route costs 10. It needs passage through Phoenicia.",
    ];
    let over_the_bypass = [connected.as_str(), "Its route costs 12."];
    let open = format!("Open to you. {far} uses it.");
    let closed = "Closed to you. None of your cities uses it.";
    let lost = format!(
        "If Phoenicia closes it, {far} is cut off: −4 gold, 2 unhappy, no spare iron (was 2)."
    );
    let shorter = format!("If Phoenicia opens it, {far} takes another way, route cost 10, was 12.");
    let longer = format!("If Phoenicia closes it, {far} takes another way, route cost 12, was 10.");
    let owner = "Road of Phoenicia";
    let rows = [
        (over_the_pass, [owner, &open, &lost], [3, 2, 4], [0, 0]),
        (
            over_the_bypass,
            [owner, closed, &shorter],
            [6, 4, 4],
            [1, 1],
        ),
        (
            over_the_bypass,
            [owner, closed, &shorter],
            [9, 6, 8],
            [1, 1],
        ),
        (over_the_pass, [owner, &open, &longer], [12, 8, 12], [1, 1]),
    ];
    for (city, link, totals, entries) in rows {
        loop {
            let order: Order = serde_json::from_value(orders.next().unwrap().clone()).unwrap();
            let actor = lab.world().map().actor;
            if order != Order::EndTurn && actor == closed_pass::RIVAL || order == Order::EndTurn {
                lab.play(actor, &order).unwrap();
            } else {
                table.give(hands, &order);
                lab.play(actor, &order).unwrap();
                let played = save(&mut table);
                assert_eq!(played.world().observe(), lab.world().observe());
            }
            if order == Order::EndTurn && actor == closed_pass::RIVAL {
                break;
            }
        }
        load(&mut table, &lab);
        let seen = &table.app().view().observation;
        let progress = seen.cities[1].progress["storehouse"];
        let science = seen.research.progress["furrows"];
        let hundredths = [progress, science, seen.gold].map(|total| total.hundredths());
        assert_eq!(hundredths, totals.map(|total: i128| 100 * total));
        read_the_network(&mut table, hands, &city, &link);
        let found = names.log_entries();
        let found = found.map(|entry| logged(&mut table, hands, &entry));
        assert_eq!(found, entries, "round {}", lab.world().round());
    }
    assert!(orders.next().is_none());
}

#[test]
fn the_closed_pass_gives_the_labs_numbers_by_pointer() {
    walk_the_closed_pass(Hands::Pointer);
}

#[test]
fn the_closed_pass_gives_the_labs_numbers_by_keyboard() {
    walk_the_closed_pass(Hands::Keyboard);
}

fn cut_off() -> Session {
    let mut game = closed_pass::opened(&closed_pass::fixture()["world"]);
    closed_pass::next_round(&mut game, &[]);
    closed_pass::next_round(&mut game, &[closed_pass::withdraw()]);
    game
}

fn uneasy_rules() -> String {
    let mut rules: Value = serde_json::from_str(RULES).unwrap();
    rules["entries"]["unhappiness"] = json!({
        "source": {"happiness": {
            "rounds_between_censuses": 5, "smallest_city": 100,
            "percent_of_median": 75, "percent_per_city": 1,
            "happy_in_capital": 1, "happy_per_luxury": 1,
            "slowdown_per_point": 2, "most_slowdown": 80, "yield_loss": 10
        }},
        "effects": []
    });
    rules.to_string()
}

#[test]
fn a_closure_counts_each_unhappy_citizen_once_and_says_what_it_does_to_the_score() {
    let rules = uneasy_rules();
    let opened = |name: &str, game: &Session| {
        let folder = fresh_folder(name);
        fs::create_dir_all(&folder).unwrap();
        let mut table = Table::open_under(&rules, folder, LAPTOP);
        load(&mut table, game);
        table
    };
    let world = closed_pass::fixture()["world"].clone();
    let world = serde_json::from_value(world).unwrap();
    let mut game = Session::new(world, &rules).unwrap();
    closed_pass::next_round(&mut game, &[]);
    let far = Names::of(&game).far;
    let mut table = opened("uneasy-open", &game);
    table.key(Key::N);
    table.point(Hands::Keyboard, PASS);
    let lost = format!(
        "If Phoenicia closes it, {far} is cut off: −0.30 production, −4 gold, −0.20 science, \
         +2 unhappy, no spare iron (was 2)."
    );
    assert_shows(&table, &[lost.as_str(), "Happiness: 25, was 100."]);

    closed_pass::next_round(&mut game, &[closed_pass::withdraw()]);
    let mut table = opened("uneasy-closed", &game);
    table.select(Hands::Keyboard, FAR, Selection::City(B));
    assert_shows(
        &table,
        &["Stopped: 3.60 gold each turn, the shared iron (2 spare). 2 citizens unhappy."],
    );
}

#[test]
fn a_city_cut_off_says_what_stopped_who_can_open_the_road_and_the_way_round() {
    for hands in BOTH {
        let mut game = cut_off();
        let names = Names::of(&game);
        let mut table = seated(&format!("cut-off-{hands:?}"), &game, LAPTOP);
        let [cut, joined] = names.log_entries();
        assert_eq!(logged(&mut table, hands, &cut), 1);
        let lost = format!("Cut off from {}", names.home);
        let mut panel = [
            lost.as_str(),
            "Stopped: 4 gold each turn, the shared iron (2 spare). 2 citizens unhappy.",
            "Still works: its own yields, units and buildings.",
            "Phoenicia can open the road at column 5, row 2.",
            "Way round: 1 more hex of road, column 5, row 4, about 3 turns for one worker.",
        ];
        table.select(hands, FAR, Selection::City(B));
        assert_shows(&table, &panel);
        assert_shows(&table, &["Swordsman: No iron to spare here."]);
        table.key(Key::Escape);
        let opened = format!(
            "If Phoenicia opens it, {} is connected: +4 gold, 2 spare iron (was 0).",
            names.far
        );
        table.key(Key::N);
        table.point(hands, HOME);
        assert_shows(&table, &["Your road, east"]);
        let shown = table.painted().into_iter().map(|(text, _)| text);
        let unchanged = "If it is damaged, nothing changes for you.";
        assert_eq!(shown.filter(|text| text == unchanged).count(), 2);
        table.key(Key::N);
        table.key(Key::Escape);
        let closed = "Closed to you. None of your cities uses it.";
        read_the_network(&mut table, hands, &panel, &[closed, &opened]);

        table.give(hands, &closed_pass_road());
        panel[4] = "Way round: 1 more hex of road, column 5, row 4, done in 2 turns.";
        table.select(hands, FAR, Selection::City(B));
        assert_shows(&table, &panel);
        table.key(Key::Escape);
        game = save(&mut table);
        for _ in 0..2 {
            assert_eq!(logged(&mut table, hands, &joined), 0);
            closed_pass::next_round(&mut game, &[]);
            load(&mut table, &game);
        }
        assert_eq!(logged(&mut table, hands, &joined), 1);
        table.select(hands, FAR, Selection::City(B));
        assert_shows(&table, &[&format!("Connected to {}: +4 gold", names.home)]);
    }
}

fn closed_pass_road() -> Order {
    let road = json!({"improve": {"worker": 2, "improvement": "road"}});
    serde_json::from_value(road).unwrap()
}

fn hover(table: &mut Table, at: Hex) {
    let at = table.app().projection().center_of(at);
    table.gesture(Gesture::Point(at));
    table.draw();
}

#[test]
fn a_road_nobody_has_seen_changes_nothing_in_the_window() {
    let told = closed_pass::with_the_pass_out_of_sight();
    let mut untold = told.clone();
    let hidden = closed_pass::tile_of(&mut untold, HIDDEN);
    hidden.as_object_mut().unwrap().remove("road").unwrap();
    let [mut told, mut untold] = [("told", told), ("untold", untold)].map(|(name, world)| {
        let mut table = seated(
            &format!("unseen-{name}"),
            &closed_pass::opened(&world),
            MONITOR,
        );
        show_connections(&mut table, Hands::Keyboard);
        table
    });
    let far = told.app().view().observation.cities[1].at;
    let mut compare = |visit: &dyn Fn(&mut Table)| {
        for table in [&mut told, &mut untold] {
            visit(table);
            assert!(!table.reads("Phoenicia") && !table.reads("Road of"));
        }
        assert!(told.shapes() == untold.shapes());
    };
    for (at, selection) in [(HOME, Selection::City(A)), (far, Selection::City(B))] {
        compare(&|table| table.select(Hands::Keyboard, at, selection));
        for row in 0..9 {
            for column in 0..13 {
                compare(&|table| table.point(Hands::Keyboard, hex(column, row)));
            }
        }
    }
    compare(&|table| assert!(table.reads("No road you know of joins it to")));
    for table in [&mut told, &mut untold] {
        table.key(Key::Escape);
        table.bring_into_view(HIDDEN);
        hover(table, HIDDEN);
        assert!(table.reads("Unexplored") && !table.reads("Phoenicia"));
    }
}

#[test]
fn a_damaged_road_says_who_can_repair_it_and_what_that_brings() {
    let mut game = closed_pass::opened(&closed_pass::hidden_road(hex(6, 7)));
    closed_pass::give(&mut game, &closed_pass::walk([6, 5, 4])).unwrap();
    let damaged = closed_pass::with_road(&game, HIDDEN, "damaged");
    let name = Names::of(&game).far;
    let far = game.world().inspect_city(B).unwrap().at;
    for hands in BOTH {
        let mut table = seated(&format!("damaged-{hands:?}"), &damaged, LAPTOP);
        show_connections(&mut table, hands);
        table.select(hands, far, Selection::City(B));
        assert_shows(
            &table,
            &["A worker can repair the road at column 6, row 2."],
        );
        table.key(Key::Escape);
        table.point(hands, HIDDEN);
        let repaired =
            format!("Once repaired, {name} is connected: +4 gold, 2 spare iron (was 0).");
        assert_shows(
            &table,
            &[
                "Road on open land",
                "Damaged. None of your cities uses it.",
                &repaired,
            ],
        );
    }
    let by_the_owner = closed_pass::with_road(&cut_off(), PASS, "damaged");
    let mut table = seated("damaged-and-closed", &by_the_owner, LAPTOP);
    table.select(Hands::Keyboard, FAR, Selection::City(B));
    assert_shows(
        &table,
        &["Phoenicia can open and repair the road at column 5, row 2."],
    );
}

#[test]
fn a_remembered_road_is_dotted_and_promises_only_a_maybe() {
    let mut world = closed_pass::with_the_pass_out_of_sight();
    let scout = json!({"owner": 1, "id": 2, "kind": "scout", "at": closed_pass::LOOKOUT});
    world["units"] = json!([scout]);
    let mut game = closed_pass::opened(&world);
    let dots = |table: &Table| {
        let place = table.app().projection();
        let [from, to] = [HIDDEN, hex(7, 2)].map(|at| place.center_of(at));
        let gap = Rect::from_two_pos(from.lerp(to, 0.2), from.lerp(to, 0.45));
        let gap = gap.expand(STRAY * place.radius);
        let shapes = table.shapes().into_iter();
        let dots = shapes.filter(|(shape, _)| match shape {
            Shape::Circle(dot) => dot.radius < 6.0 && gap.contains(dot.center),
            _ => false,
        });
        dots.count()
    };
    let far = Names::of(&game).far;
    for (name, sees, promise) in [("seen", true, "is"), ("remembered", false, "may be")] {
        if !sees {
            closed_pass::give(&mut game, &closed_pass::walk([5, 6, 7])).unwrap();
        }
        let mut table = seated(&format!("road-{name}"), &game, LAPTOP);
        let map = &table.app().view().observation.map;
        assert_eq!(map.visible.contains(&HIDDEN), sees);
        table.key(Key::N);
        table.point(Hands::Keyboard, HIDDEN);
        let promised =
            format!("opens it, {far} {promise} connected: +4 gold, 2 spare iron (was 0).");
        assert!(table.reads(&promised), "{name}");
        assert_eq!(dots(&table) > 1, !sees, "{name}");
    }
}

#[test]
fn a_city_nobody_has_linked_is_told_apart_from_one_cut_off() {
    for (name, sources, way) in [
        (
            "locked",
            json!([]),
            "Building a road needs Stone cutting first.",
        ),
        (
            "known",
            json!(["stone_cutting"]),
            "To connect it: 4 more hexes of road, about 12 turns for one worker.",
        ),
    ] {
        let world = json!({
            "map": {"columns": 9, "rows": 5, "tiles": []},
            "city_center": {}, "buildings": [], "sources": sources,
            "settler": {"id": 1, "at": hex(1, 2)},
            "cities": [{"owner": 1, "at": hex(1, 2)}, {"owner": 1, "at": hex(6, 2)}]
        });
        let game = closed_pass::opened(&world);
        let home = Names::of(&game).home;
        let mut table = seated(&format!("never-linked-{name}"), &game, LAPTOP);
        table.select(Hands::Keyboard, hex(6, 2), Selection::City(B));
        assert_shows(&table, &[&format!("Not connected to {home}. N shows why.")]);
        table.key(Key::N);
        assert_shows(
            &table,
            &[
                &format!("Not connected to {home}"),
                &format!("No road you know of joins it to {home}."),
                way,
            ],
        );
    }
}

#[test]
fn a_right_that_ends_says_when() {
    let mut world = closed_pass::fixture()["world"].clone();
    world["passage_rights"][0]["until"] = json!(9);
    let game = closed_pass::opened(&world);
    let mut table = seated("until", &game, LAPTOP);
    let route = "Its route costs 10. It needs passage through Phoenicia until round 9.";
    let far = Names::of(&game).far;
    let link = format!("Open to you until round 9. {far} uses it.");
    read_the_network(&mut table, Hands::Keyboard, &[route], &[&link]);
}

#[test]
fn a_crossing_names_each_road_by_its_side() {
    let game = closed_pass::opened(&closed_pass::with_bypass());
    let mut table = seated("crossing", &game, LAPTOP);
    table.key(Key::N);
    for hands in BOTH {
        table.point(hands, hex(8, 3));
        assert!(table.reads("Your road") && !table.reads("Your road, "));
        table.point(hands, FAR);
        assert_shows(&table, &["Your road, west", "Your road, southeast"]);
    }
}

#[test]
fn the_overlay_keeps_every_text_apart_at_every_zoom() {
    for (screen, size) in [("laptop", LAPTOP), ("monitor", MONITOR)] {
        for (state, game) in [
            ("open", closed_pass::opened(&closed_pass::with_bypass())),
            ("closed", cut_off()),
        ] {
            let mut table = seated(&format!("overlay-{state}-{screen}"), &game, size);
            table.key(Key::N);
            for yields in [false, true] {
                for _ in 0..4 {
                    table.key(Key::Plus);
                }
                for _ in 0..9 {
                    let texts = table.map_texts();
                    assert_eq!(overlapping(&texts), None, "{state} {screen} {yields}");
                    assert!(table.smallest_text() >= SMALLEST_TEXT);
                    table.key(Key::Minus);
                }
                table.key(Key::Y);
            }
        }
    }
}

#[test]
fn every_road_in_view_is_drawn_and_the_overlay_follows_it_once() {
    let game = closed_pass::opened(&closed_pass::with_bypass());
    let mut table = seated("strokes", &game, LAPTOP);
    let map = game.world().map().clone();
    let has_road = |at: &Hex| {
        let seen = map.tiles.get(at);
        seen.is_some_and(|seen| seen.tile.road.is_some())
    };
    let roads = map.tiles.keys().copied().filter(has_road);
    let steps: Vec<_> = roads
        .flat_map(|at| map.size.neighbors(at).map(move |next| [at, next]))
        .filter(|[at, next]| at < next && has_road(next))
        .collect();
    let around = [
        Key::ArrowRight,
        Key::ArrowDown,
        Key::ArrowLeft,
        Key::ArrowLeft,
        Key::ArrowUp,
    ];
    let mut checked = 0;
    table.key(Key::N);
    for _ in 0..4 {
        for pan in around {
            table.key_with(Modifiers::SHIFT, pan);
            let place = table.app().projection();
            let landscape = landscape(&table);
            for &ends in &steps {
                let in_view = ends.map(|at| place.area.contains(place.center_of(at)));
                if in_view == [false; 2] {
                    continue;
                }
                let ways = way_between(&table, ends);
                assert_eq!(ways.len(), 2, "a line and its casing over {ends:?}");
                assert_eq!(ways[0], ways[1]);
                for share in [0.12, 0.3, 0.45, 0.55, 0.7, 0.88] {
                    let at = along(&ways[0], share);
                    if place.area.contains(at) {
                        assert!(is_paved(&landscape, at), "{ends:?} at {at}");
                        checked += 1;
                    }
                }
            }
        }
        table.key(Key::Plus);
    }
    let overlaid = landscape(&table);
    table.key(Key::N);
    assert!(landscape(&table) == overlaid, "the overlay hides no road");
    for ends in steps {
        assert!(way_between(&table, ends).is_empty());
    }
    assert!(checked > 500, "{checked}");
}

#[test]
fn a_blocked_road_carries_a_mark_that_is_filled_where_it_isolates_a_city() {
    let mut walked = closed_pass::opened(&closed_pass::hidden_road(hex(6, 7)));
    closed_pass::give(&mut walked, &closed_pass::walk([6, 5, 4])).unwrap();
    let mut detour = closed_pass::opened(&closed_pass::with_bypass());
    closed_pass::next_round(&mut detour, &[closed_pass::withdraw()]);
    let open = closed_pass::opened(&closed_pass::fixture()["world"]);
    let gates = [[hex(4, 2), PASS], [PASS, hex(6, 2)]];
    let damaged = closed_pass::with_road(&walked, HIDDEN, "damaged");
    let mut fills = Vec::new();
    for (name, game, ends, expected) in [
        ("open", open, &gates[..], 0),
        ("isolating", cut_off(), &gates, 1),
        ("detour", detour, &gates, 1),
        ("broken", damaged, &[[HIDDEN; 2]], 1),
    ] {
        let mut table = seated(&format!("marks-{name}"), &game, LAPTOP);
        table.bring_into_view(ends[0][0]);
        let place = table.app().projection();
        let middle =
            |[one, other]: &[Hex; 2]| place.center_of(*one).lerp(place.center_of(*other), 0.5);
        let places: Vec<_> = ends.iter().map(middle).collect();
        assert_eq!(blocks(&table, &places), [], "{name} without the overlay");
        table.key(Key::N);
        let found = blocks(&table, &places);
        assert_eq!(found.len(), expected, "{name}");
        fills.extend(found);
    }
    let [isolating, detour, broken] = fills[..] else {
        panic!("{fills:?}")
    };
    assert!(isolating != detour && broken != detour && broken != isolating);
}

#[test]
fn what_a_road_does_follows_the_game_while_the_overlay_stays_on() {
    let game = closed_pass::opened(&closed_pass::fixture()["world"]);
    let far = Names::of(&game).far;
    let mut table = seated("refreshed", &game, LAPTOP);
    table.key(Key::N);
    let used = format!("{far} uses it.");
    assert!(table.app().cursor() == HOME && table.reads(&used));
    load(&mut table, &cut_off());
    assert!(table.app().cursor() == HOME && !table.reads(&used));
    assert!(table.reads("None of your cities uses it."));
}

#[test]
fn an_overlay_closed_before_a_reply_leaves_no_text_behind() {
    let game = closed_pass::opened(&closed_pass::fixture()["world"]);
    let mut table = seated("closed-early", &game, LAPTOP);
    table.key(Key::N);
    table.select(
        Hands::Keyboard,
        closed_pass::GAP,
        Selection::Unit(UnitId(2)),
    );
    table.point(Hands::Keyboard, PASS);
    assert!(table.reads("Road of Phoenicia"));
    for key in [Key::R, Key::S, Key::N] {
        table.gesture(Gesture::Key(Modifiers::NONE, key));
        table.harness.run_steps(1);
    }
    table.settle();
    table.point(Hands::Keyboard, hex(9, 0));
    assert!(!table.reads("Road of Phoenicia"));
}

#[test]
fn a_city_behind_two_blocked_roads_says_both_are_needed() {
    let mut world = closed_pass::fixture()["world"].clone();
    closed_pass::tile_of(&mut world, hex(3, 2))["road"] = json!("damaged");
    let mut game = closed_pass::opened(&world);
    closed_pass::next_round(&mut game, &[closed_pass::withdraw()]);
    let mut table = seated("two-blocks", &game, LAPTOP);
    table.select(Hands::Keyboard, FAR, Selection::City(B));
    let both = [
        "A worker must repair the road at column 3, row 2.",
        "Phoenicia must open the road at column 5, row 2.",
    ];
    assert_shows(&table, &both);
}

#[test]
fn a_way_that_runs_out_of_sight_says_it_may_not_work() {
    let mut world = closed_pass::hidden_road(closed_pass::LOOKOUT);
    let gap = closed_pass::tile_of(&mut world, hex(4, 2));
    gap.as_object_mut().unwrap().remove("road").unwrap();
    let mut game = closed_pass::opened(&world);
    let far = game.world().inspect_city(B).unwrap().at;
    let way = "To connect it: 1 more hex of road, column 4, row 2, about 3 turns for one worker.";
    for (name, doubt) in [
        ("sure", ""),
        (
            "unsure",
            " Part of the way is out of sight, so it may not work.",
        ),
    ] {
        let mut table = seated(&format!("way-{name}"), &game, LAPTOP);
        table.select(Hands::Keyboard, far, Selection::City(B));
        table.key(Key::N);
        assert_shows(&table, &[&format!("{way}{doubt}")]);
        if name == "sure" {
            closed_pass::give(&mut game, &closed_pass::walk([5, 6, 7])).unwrap();
        }
    }
}

#[test]
fn a_right_over_part_of_a_road_is_not_called_open() {
    let mut world = closed_pass::fixture()["world"].clone();
    let end = closed_pass::tile_of(&mut world, hex(6, 2));
    end.as_object_mut().unwrap().remove("road").unwrap();
    let beyond = hex(5, 1);
    let land = closed_pass::tile_of(&mut world, beyond);
    land.as_object_mut().unwrap().remove("terrain").unwrap();
    let game = closed_pass::opened(&world);
    for (name, game, standing) in [
        ("whole", closed_pass::opened(&world), "Open to you."),
        (
            "part",
            closed_pass::with_road(&game, beyond, "complete"),
            "Open to you only in part.",
        ),
    ] {
        let mut table = seated(&format!("right-{name}"), &game, LAPTOP);
        table.key(Key::N);
        table.point(Hands::Keyboard, PASS);
        assert_shows(
            &table,
            &[&format!("{standing} None of your cities uses it.")],
        );
    }
}
