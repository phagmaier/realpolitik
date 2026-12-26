mod measure;
mod real_window;
#[allow(dead_code)]
mod table;
#[allow(dead_code)]
mod window;

use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use desktop::{Command, Selection};
use eframe::egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, Vec2, vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use rivals::{Memory, Turn};
use serde::Deserialize;
use session::{Instruction, Session, Standing};
use sim::{
    ActorId, CityId, Event as Outcome, Hex, Improvement, Observation, Order, Unit, UnitDefinition,
    UnitId, UnitKind, WorldDefinition,
};
use table::{Hands, Table, fresh_folder, plan_turn, title};
use window::Gesture;

const RULES: &str = include_str!("../../../../content/rules.json");
const OPENING: &str = include_str!("../../../../scenarios/rival.json");
const HUMAN: ActorId = ActorId(1);
const SETTLER: Selection = Selection::Unit(UnitId(1));
const WARRIOR: Selection = Selection::Unit(UnitId(2));
const SCOUT: Selection = Selection::Unit(UnitId(3));
const CAPITAL: Selection = Selection::City(CityId(1));
const START: Hex = Hex { column: 3, row: 3 };
const LAPTOP: Vec2 = vec2(1128.0, 752.0);
const MONITOR: Vec2 = vec2(1920.0, 1080.0);
const LAST_ROUND: u32 = 60;
const PANEL_MARGIN: f32 = 12.0;

fn headless() -> Session {
    #[derive(Deserialize)]
    struct Scenario {
        world: WorldDefinition,
    }
    let scenario: Scenario = serde_json::from_str(OPENING).unwrap();
    Session::new(scenario.world, RULES).unwrap()
}

fn played_to(round: u32) -> Session {
    let mut session = headless();
    let mut memory = Memory::default();
    let book = session.world().rulebook().clone();
    while session.world().round() < round {
        let mut turn = Turn::new(&mut memory);
        loop {
            let decision = turn.next(&session.world().observe(), &book);
            session.play(HUMAN, &decision.order).unwrap();
            if decision.order == Order::EndTurn {
                break;
            }
        }
    }
    session
}

fn opened(name: &str) -> Table {
    Table::open(fresh_folder(name), LAPTOP)
}

fn with_capital(name: &str) -> Table {
    let mut table = opened(name);
    let settler = UnitId(1);
    table.give(Hands::Keyboard, &Order::FoundCity { settler });
    assert_eq!(table.app().selection(), CAPITAL);
    table
}

fn round(table: &Table) -> u32 {
    table.app().view().observation.round
}

fn agrees(table: &Table, plain: &Session, after: &Order) {
    let shown = table.app().view();
    let world = plain.world();
    let context = format!("round {} after {after:?}", world.round());
    assert_eq!(shown.observation, world.observe(), "{context}");
    assert_eq!(shown.unresolved, world.unresolved_decisions(), "{context}");
}

fn land_to_lock(table: &Table) -> Option<Order> {
    let view = table.app().view();
    let city = view.observation.cities.first()?;
    let mut land = city.territory.iter().copied();
    let tile = land.find(|&tile| {
        !city.worked_tiles.contains(&tile)
            && view
                .observation
                .preview_lock(&view.book, city, tile)
                .is_ok()
    })?;
    let city = city.city;
    Some(Order::LockCitizen { city, tile })
}

fn land_to_release(table: &Table) -> Option<Order> {
    let mut cities = table.app().view().observation.cities.iter();
    cities.find_map(|city| {
        let (city, &tile) = (city.city, city.locked_tiles.first()?);
        Some(Order::ReleaseCitizen { city, tile })
    })
}

fn previews_match_outcomes(table: &Table) {
    let view = table.app().view();
    let seen = &view.observation;
    let play = |order: Order| {
        let mut world = table.desk.session().world().clone();
        world.apply(&order).map(|_| world.observe())
    };
    let everywhere: Vec<_> = seen.map.size.hexes_within(START, u16::MAX).collect();
    for city in &seen.cities {
        for &tile in &everywhere {
            let city = |cities: &[sim::CityView]| {
                let mut cities = cities.iter();
                cities
                    .find(|other| other.city == city.city)
                    .unwrap()
                    .clone()
            };
            let before = city(&seen.cities);
            let bought = play(Order::BuyTile {
                city: before.city,
                tile,
            });
            let price = bought.map(|after| seen.gold - after.gold);
            assert_eq!(seen.preview_purchase(&before, tile), price, "buy {tile}");
            let id = before.city;
            let locked = play(Order::LockCitizen { city: id, tile });
            let preview = seen.preview_lock(&view.book, &before, tile);
            assert_eq!(preview, locked.map(|after| city(&after.cities)));
            let released = play(Order::ReleaseCitizen { city: id, tile });
            let preview = seen.preview_release(&view.book, &before, tile);
            assert_eq!(preview, released.map(|after| city(&after.cities)));
        }
    }
    for city in &seen.cities {
        for (product, refusal) in view.book.offers(city, &seen.effects) {
            let queue = vec![product.id.to_owned()];
            let order = Order::SetProduction {
                city: city.city,
                queue,
            };
            assert_eq!(play(order).err(), refusal, "make {}", product.id);
        }
    }
    for unit in &seen.map.units {
        for improvement in Improvement::ALL {
            let worker = unit.id;
            let built = play(Order::Improve {
                worker,
                improvement,
            });
            let project = built.map(|after| {
                let mut projects = after.projects.into_iter();
                projects.find(|project| project.worker == worker).unwrap()
            });
            let preview = seen.preview_improvement(&view.book, worker, improvement);
            assert_eq!(preview, project, "{improvement:?} by {worker:?}");
        }
    }
}

fn consequences_need_no_scrolling(table: &Table) {
    let height = |rect: &Rect| rect.height();
    let buttons = table.buttons().into_iter().map(|(_, rect)| rect);
    let next = buttons.max_by(|a, b| height(a).total_cmp(&height(b)));
    let next = next.unwrap();
    let mut texts = table.texts();
    texts.retain(|(text, _)| {
        let starts = [
            "Takes the",
            "Sends the",
            "Keeps the",
            "The governor",
            "Growth: ",
        ];
        starts.iter().any(|start| text.starts_with(start)) || text.contains(", was ")
    });
    assert!(!texts.is_empty(), "nothing says what the citizen does");
    for (text, rect) in texts {
        assert!(rect.bottom() < next.top(), "{text} at {rect}, {next}");
        assert!(rect.height() < 17.0 || !text.contains("column"), "{text}");
    }
}

fn every_screen_fits(table: &mut Table) {
    let cities: Vec<_> = table.app().view().observation.cities.clone();
    let window = table.harness.ctx.content_rect();
    let unclipped = window.with_max_y(window.bottom() - PANEL_MARGIN);
    let fits = |table: &Table, screen: &str| {
        for (text, rect) in table.texts() {
            assert!(unclipped.contains_rect(rect), "{screen}: {text} at {rect}");
        }
    };
    for city in cities {
        table.select(Hands::Keyboard, city.at, Selection::City(city.city));
        fits(table, "city");
        let idle = |tile: &&Hex| **tile != city.at && !city.worked_tiles.contains(tile);
        let idle = city.territory.iter().find(idle);
        for &tile in idle.into_iter().chain(&city.locked_tiles) {
            table.point(Hands::Keyboard, tile);
            consequences_need_no_scrolling(table);
        }
    }
    for (screen, key) in [
        ("technology", Key::T),
        ("games", Key::F10),
        ("settings", Key::F2),
        ("guide", Key::F1),
    ] {
        table.key(key);
        fits(table, screen);
    }
    table.key(Key::Escape);
}

fn plays_like_the_headless_game(name: &str, hands: Hands, size: Vec2) {
    let mut table = Table::open(fresh_folder(name), size);
    let mut plain = headless();
    let mut memory = Memory::default();
    let mut carry_out = |table: &mut Table, order: &Order| {
        let answered = table.give(hands, order);
        assert!(
            !answered.is_empty(),
            "{order:?}: {:?}",
            table.app().notice()
        );
        plain.play(HUMAN, order).unwrap();
        agrees(table, &plain, order);
    };
    while round(&table) < LAST_ROUND {
        if round(&table).is_multiple_of(15) {
            previews_match_outcomes(&table);
            every_screen_fits(&mut table);
            for next in [land_to_release, land_to_lock] {
                if let Some(order) = next(&table) {
                    carry_out(&mut table, &order);
                }
            }
        }
        plan_turn(&mut table, &mut memory, &mut carry_out);
    }
    let seen = &table.app().view().observation;
    assert!(seen.cities.len() >= 2, "{} cities", seen.cities.len());
    assert!(seen.research.known.len() >= 4, "{:?}", seen.research.known);
}

#[test]
fn sixty_rounds_by_pointer_match_the_headless_game() {
    plays_like_the_headless_game("pointer", Hands::Pointer, LAPTOP);
}

#[test]
fn sixty_rounds_by_keyboard_match_the_headless_game() {
    plays_like_the_headless_game("keyboard", Hands::Keyboard, MONITOR);
}

#[test]
fn clicks_pick_the_hex_under_the_pointer_at_every_zoom() {
    let mut table = opened("picking");
    for key in [
        Key::Num0,
        Key::Minus,
        Key::Minus,
        Key::Plus,
        Key::Plus,
        Key::Plus,
        Key::Plus,
    ] {
        table.key(key);
        let place = table.app().projection();
        let size = table.app().view().observation.map.size;
        let inside = place.area.shrink(2.0);
        let mut picked = 0;
        for hex in size.hexes_within(START, u16::MAX) {
            let center = place.center_of(hex);
            for corner in place.corners(hex) {
                let near = center + (corner - center) * 0.96;
                if inside.contains(near) {
                    assert_eq!(place.hex_at(near, size), Some(hex));
                }
            }
            let near = center + (place.corners(hex)[0] - center) * 0.9;
            if inside.contains(near) {
                table.click(near);
                assert_eq!(table.app().cursor(), hex, "clicked {near}");
                picked += 1;
            }
        }
        assert!(picked >= 20, "only {picked} hexes in view");
    }
}

#[test]
fn pointer_and_keyboard_select_the_same_things() {
    for hands in [Hands::Pointer, Hands::Keyboard] {
        let mut table = with_capital(&format!("select-{hands:?}"));
        table.key(Key::Escape);
        assert_eq!(table.app().selection(), Selection::Nothing);
        let press = |table: &mut Table| {
            table.point(hands, START);
            if hands == Hands::Keyboard {
                table.key(Key::Space);
            }
            table.app().selection()
        };
        assert_eq!(press(&mut table), WARRIOR);
        assert_eq!(press(&mut table), CAPITAL);
        assert_eq!(press(&mut table), WARRIOR);
        table.key(Key::Escape);
        assert_eq!(table.app().selection(), Selection::Nothing);
    }
}

fn try_everything(table: &mut Table) {
    for screen in [
        None,
        Key::T.into(),
        Key::F10.into(),
        Key::F2.into(),
        Key::F1.into(),
    ] {
        table.gesture(Gesture::Key(Modifiers::NONE, Key::Escape));
        table.draw();
        if let Some(screen) = screen {
            table.gesture(Gesture::Key(Modifiers::NONE, screen));
            table.draw();
        }
        for (_, rect) in table.buttons() {
            table.click_with(PointerButton::Primary, rect.center());
            table.draw();
        }
    }
    let size = table.app().view().observation.map.size;
    for hex in size.hexes_within(START, 2) {
        for selection in [SETTLER, WARRIOR, CAPITAL] {
            let unit = |id| table.app().view().unit(id).map(|unit| unit.at);
            let at = match selection {
                Selection::Unit(id) => unit(id).unwrap_or(START),
                _ => START,
            };
            let place = table.app().projection();
            table.click_with(PointerButton::Primary, place.center_of(at));
            table.click_with(PointerButton::Secondary, place.center_of(hex));
            table.click_with(PointerButton::Primary, place.center_of(hex));
        }
        for modifiers in [Modifiers::NONE, Modifiers::SHIFT] {
            for &key in Key::ALL {
                table.gesture(Gesture::Key(modifiers, key));
            }
        }
        table.draw();
    }
}

#[test]
fn nothing_changes_the_world_during_a_rival_turn_a_save_or_a_load() {
    let mut table = with_capital("blocked");
    table.key(Key::F5);
    for (modifiers, key) in [
        (Modifiers::SHIFT, Key::Enter),
        (Modifiers::NONE, Key::F5),
        (Modifiers::NONE, Key::F9),
    ] {
        table.gesture(Gesture::Key(modifiers, key));
        table.draw();
        assert!(table.app().is_waiting());
        assert_eq!(table.reads("Rivals are moving"), key == Key::Enter);
        try_everything(&mut table);
        assert!(table.app().is_waiting());
        let answered = table.desk.answer_waiting();
        assert_eq!(answered.len(), 1, "{answered:?}");
        match key {
            Key::Enter => assert_eq!(answered[0], Command::Play(Order::EndTurn)),
            Key::F5 => assert!(matches!(answered[0], Command::Save(_))),
            _ => assert!(matches!(answered[0], Command::Load(_))),
        }
        assert_eq!(table.settle(), []);
        assert!(!table.app().is_waiting());
    }
    assert_eq!(round(&table), 2, "the load returned to the quick save");
}

#[test]
fn the_map_stays_usable_while_rivals_move() {
    let mut table = with_capital("usable");
    table.gesture(Gesture::Key(Modifiers::SHIFT, Key::Enter));
    table.draw();
    let before = table.app().projection().center_of(START);
    table.gesture(Gesture::Key(Modifiers::SHIFT, Key::ArrowRight));
    table.gesture(Gesture::Key(Modifiers::NONE, Key::ArrowDown));
    table.draw();
    assert!(table.app().projection().center_of(START).x < before.x);
    assert_eq!(table.app().cursor(), Hex { column: 3, row: 4 });
    assert!(table.app().is_waiting());
}

#[test]
fn keys_pressed_within_one_frame_act_in_order() {
    let mut table = opened("one-frame");
    let keys = [Key::ArrowRight, Key::Space, Key::ArrowDown, Key::M];
    let answered = press_within_one_frame(&mut table, &keys);
    let scout = Order::Move {
        unit: UnitId(3),
        path: vec![Hex { column: 4, row: 4 }],
    };
    assert_eq!(answered, [Command::Play(scout)]);
}

#[test]
fn dragging_keeps_the_same_land_under_the_pointer() {
    for steps in [1_u8, 2, 9, 80] {
        let mut table = opened(&format!("drag-{steps}"));
        let held = table.app().projection().center_of(START);
        let shift = vec2(150.0, -90.0);
        table.gesture(Gesture::Point(held));
        table.gesture(Gesture::Button(PointerButton::Primary, true));
        for step in 1..=steps {
            let share = f32::from(step) / f32::from(steps);
            table.gesture(Gesture::Point(held + shift * share));
        }
        table.gesture(Gesture::Button(PointerButton::Primary, false));
        table.settle();
        let moved = table.app().projection().center_of(START) - held;
        assert!((moved - shift).length() < 0.01, "{steps} steps: {moved}");
        assert_eq!(table.app().selection(), Selection::Nothing);
    }
}

#[test]
fn a_late_reply_never_pulls_back_the_cursor_or_the_selection() {
    let mut table = with_capital("late-reply");
    table.select(Hands::Keyboard, START, WARRIOR);
    table.key(Key::ArrowDown);
    table.gesture(Gesture::Key(Modifiers::NONE, Key::M));
    table.gesture(Gesture::Key(Modifiers::NONE, Key::ArrowDown));
    table.settle();
    assert_eq!(table.app().cursor(), Hex { column: 3, row: 5 });

    let mut table = opened("late-city");
    table.select(Hands::Keyboard, START, SETTLER);
    table.gesture(Gesture::Key(Modifiers::NONE, Key::F));
    table.gesture(Gesture::Key(Modifiers::NONE, Key::Space));
    table.settle();
    assert_eq!(table.app().selection(), WARRIOR);
}

#[test]
fn one_button_leads_through_every_decision_and_then_ends_the_turn() {
    let mut table = opened("decisions");
    assert_eq!(table.key(Key::Enter), []);
    assert_eq!(table.app().selection(), SETTLER);
    table.key(Key::Enter);
    assert_eq!(table.app().selection(), WARRIOR);
    table.key(Key::Enter);
    table.key(Key::Enter);
    assert_eq!(table.app().selection(), SETTLER);
    table.push("Found a city");
    table.key(Key::Escape);
    table.push("Choose research");
    table.push("Furrows");
    table.push("Choose production: Memphis");
    assert_eq!(table.app().selection(), CAPITAL);
    table.push("Add Worker");
    table.push("Give orders: Warrior");
    table.push("Sleep");
    table.push("Give orders: Scout");
    table.push("Skip this turn");
    assert!(!table.has_button("End turn anyway"));
    let ended = table.push("End turn");
    assert_eq!(ended, [Command::Play(Order::EndTurn)]);
    assert_eq!(round(&table), 2);
    assert!(table.has_button("Give orders: Scout"));
    assert!(
        table.reads("1 decision waiting"),
        "the warrior still sleeps"
    );
}

fn far_walk(table: &mut Table, hands: Hands, to: Hex) -> Vec<Command> {
    table.select(hands, START, WARRIOR);
    let answered = match hands {
        Hands::Pointer => {
            table.bring_into_view(to);
            let at = table.app().projection().center_of(to);
            table.click_with(PointerButton::Secondary, at);
            table.settle()
        }
        Hands::Keyboard => {
            table.point(hands, to);
            table.key(Key::M)
        }
    };
    let warrior = table.app().view().unit(UnitId(2)).unwrap().at;
    table.select(hands, warrior, WARRIOR);
    answered
}

#[test]
fn a_long_walk_goes_the_same_way_by_pointer_by_keyboard_and_headless() {
    let to = Hex { column: 9, row: 6 };
    let walk = Instruction {
        unit: UnitId(2),
        order: Some(Standing::GoTo(to)),
    };
    let folder = fresh_folder("walk-headless");
    fs::create_dir_all(&folder).unwrap();
    let mut plain = headless();
    plain
        .enable_autosave(&folder.join("autosave.json"))
        .unwrap();
    plain.instruct(walk).unwrap();
    let map = plain.world().map();
    let left = map.journeys(*map.unit(walk.unit).unwrap()).turns(to);
    let left = format!("Maybe {} turns", left.unwrap());
    let mut tables = [Hands::Pointer, Hands::Keyboard].map(|hands| {
        let mut table = opened(&format!("walk-{hands:?}"));
        let answered = far_walk(&mut table, hands, to);
        assert_eq!(answered, [Command::Instruct(walk)]);
        assert!(table.reads("Walking to column 9, row 6"));
        assert!(table.reads(&left));
        table
    });
    let mut rounds = 0;
    while !plain.standing().is_empty() {
        plain.play(HUMAN, &Order::EndTurn).unwrap();
        let expected = fs::read(folder.join("autosave.json")).unwrap();
        for (table, hands) in tables.iter_mut().zip([Hands::Pointer, Hands::Keyboard]) {
            table.end_turn(hands);
            let written = fs::read(table.folder.join("autosave 1.json")).unwrap();
            assert!(written == expected, "round {} by {hands:?}", round(table));
        }
        rounds += 1;
        assert!(rounds < 10, "still walking");
    }
    assert!(rounds > 1, "a walk of several turns");
    for table in &tables {
        assert_eq!(table.app().view().unit(UnitId(2)).unwrap().at, to);
        assert!(!table.has_button("Stop walking"));
    }
}

#[test]
fn a_walking_unit_leaves_the_decisions_until_it_is_told_to_stop() {
    let mut table = with_capital("stop-walking");
    far_walk(&mut table, Hands::Pointer, Hex { column: 9, row: 6 });
    let waits = |table: &Table| table.reads("Give orders: Warrior");
    table.key_with(Modifiers::SHIFT, Key::Enter);
    assert!(!waits(&table));
    let at = table.app().view().unit(UnitId(2)).unwrap().at;
    table.select(Hands::Keyboard, at, WARRIOR);
    table.key(Key::S);
    let notice = Some("This unit already has orders.");
    assert_eq!(table.app().notice(), notice);
    table.push("Stop walking");
    table.key_with(Modifiers::SHIFT, Key::Enter);
    assert_eq!(table.app().view().unit(UnitId(2)).unwrap().at, at);
    table.key(Key::Escape);
    let mut prompts = 0;
    while !waits(&table) {
        table.key(Key::Enter);
        prompts += 1;
        assert!(prompts < 5, "the warrior never asks");
    }
}

#[test]
fn a_scout_explores_the_same_way_by_pointer_by_keyboard_and_headless() {
    let [explore, stop] = [Some(Standing::Explore), None].map(|order| Instruction {
        unit: UnitId(3),
        order,
    });
    let folder = fresh_folder("explore-headless");
    fs::create_dir_all(&folder).unwrap();
    let mut plain = headless();
    plain
        .enable_autosave(&folder.join("autosave.json"))
        .unwrap();
    plain.instruct(explore).unwrap();
    let mut tables = [Hands::Pointer, Hands::Keyboard].map(|hands| {
        let mut table = opened(&format!("explore-{hands:?}"));
        table.select(hands, Hex { column: 4, row: 3 }, SCOUT);
        let answered = match hands {
            Hands::Pointer => table.push("Explore"),
            Hands::Keyboard => table.key(Key::E),
        };
        assert_eq!(answered, [Command::Instruct(explore)]);
        (table, hands)
    });
    for _ in 0..6 {
        plain.play(HUMAN, &Order::EndTurn).unwrap();
        let expected = fs::read(folder.join("autosave.json")).unwrap();
        for (table, hands) in &mut tables {
            table.end_turn(*hands);
            let written = fs::read(table.folder.join("autosave 1.json")).unwrap();
            assert!(written == expected, "round {} by {hands:?}", round(table));
            assert!(!table.reads("Give orders: Scout"));
        }
    }
    for (table, hands) in &mut tables {
        let at = table.app().view().unit(UnitId(3)).unwrap().at;
        table.select(*hands, at, SCOUT);
        assert!(table.reads("Exploring"));
        assert!(!table.has_button("Explore"));
        let answered = match hands {
            Hands::Pointer => table.push("Stop exploring"),
            Hands::Keyboard => table.key(Key::X),
        };
        assert_eq!(answered, [Command::Instruct(stop)]);
        assert!(table.has_button("Explore"));
        table.end_turn(*hands);
        assert_eq!(table.app().view().unit(UnitId(3)).unwrap().at, at);
    }
}

#[test]
fn a_unit_that_cannot_explore_or_has_nothing_left_to_see_says_so() {
    let mut table = opened("explore-refused");
    table.select(Hands::Keyboard, START, SETTLER);
    assert!(!table.has_button("Explore"));
    table.key(Key::E);
    let refused = "Only scouts and warriors explore.";
    assert_eq!(table.app().notice(), Some(refused));
    table.select(Hands::Keyboard, START, WARRIOR);
    table.push("Explore");
    let nothing = "Nothing near your cities is left to see.";
    assert_eq!(table.app().notice(), Some(nothing));

    let mut table = with_capital("explored");
    table.select(Hands::Keyboard, START, WARRIOR);
    table.push("Explore");
    let alert = format!("Warrior stopped. {nothing}");
    table.key(Key::Escape);
    while !table.reads(&alert) {
        table.key_with(Modifiers::SHIFT, Key::Enter);
        assert!(round(&table) < 20, "still exploring");
    }
    table.push(&alert);
    assert_eq!(table.app().selection(), WARRIOR);
    assert!(table.has_button("Explore"));
}

#[test]
fn a_sleeping_unit_is_still_asleep_after_loading() {
    let mut table = with_capital("asleep");
    table.select(Hands::Keyboard, START, WARRIOR);
    table.key(Key::Z);
    table.key(Key::F5);
    table.select(Hands::Keyboard, START, WARRIOR);
    table.key(Key::Z);
    assert!(table.has_button("Sleep"));
    table.key(Key::F9);
    table.select(Hands::Keyboard, START, WARRIOR);
    assert!(table.has_button("Wake"));
}

#[test]
fn a_walk_that_is_stopped_raises_an_alert_that_says_why() {
    let mut table = opened("walk-stopped");
    let scout = Hex { column: 4, row: 3 };
    far_walk(&mut table, Hands::Pointer, scout);
    assert!(table.reads("Walking to column 4, row 3"));
    assert!(table.reads("1 turn"));
    table.key(Key::Escape);
    table.key_with(Modifiers::SHIFT, Key::Enter);
    table.push("Warrior stopped. Column 4, row 3 is occupied.");
    assert_eq!(table.app().selection(), WARRIOR);
    assert!(table.has_button("Give orders: Scout"));
    assert!(!table.has_button("Stop walking"));
}

#[test]
fn an_alert_jumps_to_its_cause() {
    let mut table = with_capital("alerts");
    table.key(Key::Escape);
    table.key_with(Modifiers::SHIFT, Key::Enter);
    table.push("Memphis lost 2 production: nothing was queued");
    assert_eq!(table.app().selection(), CAPITAL);
}

#[test]
fn every_refusal_says_why() {
    let mut table = with_capital("refusals");
    table.select(Hands::Keyboard, START, WARRIOR);
    for (hex, reason) in [
        (START, "The unit is already there."),
        (Hex { column: 5, row: 3 }, "Column 5, row 3 is impassable."),
    ] {
        table.point(Hands::Keyboard, hex);
        assert_eq!(table.key(Key::M), []);
        assert_eq!(table.app().notice(), Some(reason));
        assert!(table.reads(reason));
    }
    table.select(Hands::Keyboard, START, CAPITAL);
    assert!(table.reads("Settler: Needs four citizens."));
    let farther = Hex { column: 3, row: 5 };
    table.point(Hands::Keyboard, farther);
    assert!(
        table.reads("Not enough gold."),
        "a dashed hex names its refusal"
    );
    table.key(Key::B);
    assert_eq!(table.app().notice(), Some("Not enough gold."));
}

#[test]
fn games_save_load_and_survive_a_damaged_file() {
    let mut table = with_capital("games");
    table.key(Key::F10);
    table.harness.get_by_label("Name").click();
    table.draw();
    table.harness.get_by_label("Name").type_text("Two rivers");
    table.settle();
    let saved = table.push("Save game");
    let path = table.folder.join("Two rivers.json");
    assert_eq!(saved, [Command::Save(path.clone())]);
    assert!(table.has_button("Replace this save"));
    let kept = table.app().view().observation.clone();
    table.key(Key::Escape);
    table.key_with(Modifiers::SHIFT, Key::Enter);
    table.key_with(Modifiers::SHIFT, Key::Enter);
    assert_eq!(round(&table), 3);
    assert!(table.folder.join("autosave 1.json").exists());

    fs::write(&path, "{").unwrap();
    let played = table.app().view().observation.clone();
    table.key(Key::F10);
    table.push("Load Two rivers");
    let notice = table.app().notice().unwrap();
    assert!(
        notice.starts_with("Not loaded, so your game is unchanged."),
        "{notice}"
    );
    assert_eq!(table.app().view().observation, played);

    table.harness.get_by_label("Name").click();
    table.settle();
    table.push("Replace this save");
    table.key(Key::Escape);
    table.key_with(Modifiers::SHIFT, Key::Enter);
    assert_eq!(round(&table), 4);
    table.key(Key::F10);
    table.push("Load Two rivers");
    assert_eq!(table.app().view().observation, played);
    assert_ne!(played, kept);
}

#[test]
fn a_stopped_session_says_so_and_takes_no_more_orders() {
    let Table {
        mut harness, desk, ..
    } = with_capital("stopped");
    drop(desk);
    harness.run_steps(2);
    let notice = harness.state().notice().unwrap();
    assert!(notice.starts_with("The game stopped"), "{notice}");
    assert!(
        harness
            .get_by_label_contains("Give orders: Warrior")
            .accesskit_node()
            .is_disabled()
    );
}

fn rounds_saved(folder: &Path) -> Vec<(String, u32)> {
    let files = fs::read_dir(folder).unwrap();
    let mut saved: Vec<_> = files
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().unwrap() == "json")
        .map(|path| {
            let game = Session::load(&path, RULES).unwrap();
            let name = path.file_stem().unwrap().to_str().unwrap().to_owned();
            (name, game.world().round())
        })
        .collect();
    saved.sort();
    saved
}

fn saved(name: &str, round: u32) -> (String, u32) {
    (name.to_owned(), round)
}

#[test]
fn a_loaded_game_leaves_the_other_games_autosave_alone() {
    let mut table = with_capital("left-behind");
    table.key(Key::F5);
    for _ in 0..4 {
        table.key_with(Modifiers::SHIFT, Key::Enter);
    }
    table.key(Key::F9);
    table.key_with(Modifiers::SHIFT, Key::Enter);
    let expected = [
        saved("autosave 1", 5),
        saved("autosave 2", 2),
        saved("quicksave", 1),
    ];
    assert_eq!(rounds_saved(&table.folder), expected);
}

#[test]
fn two_open_games_never_share_an_autosave() {
    let folder = fresh_folder("two-windows");
    let mut first = Table::open(folder.clone(), LAPTOP);
    let mut second = Table::open(folder.clone(), LAPTOP);
    for _ in 0..3 {
        first.key_with(Modifiers::SHIFT, Key::Enter);
    }
    second.key_with(Modifiers::SHIFT, Key::Enter);
    let expected = [saved("autosave 1", 4), saved("autosave 2", 2)];
    assert_eq!(rounds_saved(&folder), expected);
}

#[test]
fn a_window_left_open_keeps_its_autosave_while_another_uses_up_the_rest() {
    let folder = fresh_folder("idle-window");
    let mut idle = Table::open(folder.clone(), LAPTOP);
    for _ in 0..5 {
        idle.key_with(Modifiers::SHIFT, Key::Enter);
    }
    let mut busy = Table::open(folder.clone(), LAPTOP);
    busy.key(Key::F5);
    for _ in 0..12 {
        busy.key_with(Modifiers::SHIFT, Key::Enter);
        busy.key(Key::F9);
    }
    assert_eq!(rounds_saved(&folder)[0], saved("autosave 1", 6));
    idle.key_with(Modifiers::SHIFT, Key::Enter);
    let saves = rounds_saved(&folder);
    assert_eq!(saves[0], saved("autosave 1", 7));
    assert!(saves[1..10].iter().all(|(_, round)| *round == 2));
}

#[test]
fn the_oldest_autosave_makes_room_unless_it_was_just_loaded() {
    let folder = fresh_folder("ten-games");
    fs::create_dir_all(&folder).unwrap();
    let game = played_to(3);
    let now = SystemTime::now();
    for slot in 1..=10_u32 {
        let path = folder.join(format!("autosave {slot}.json"));
        game.save(&path).unwrap();
        let file = fs::File::options().write(true).open(&path).unwrap();
        let age = Duration::from_secs(u64::from(20 - slot) * 3600);
        file.set_modified(now - age).unwrap();
    }
    let mut table = Table::open(folder.clone(), LAPTOP);
    table.key(Key::F10);
    table.push("Load Autosave 1");
    table.key_with(Modifiers::SHIFT, Key::Enter);
    let saves = rounds_saved(&folder);
    assert_eq!(saves.len(), 10);
    let changed: Vec<_> = saves.iter().filter(|(_, round)| *round != 3).collect();
    assert_eq!(changed, [&saved("autosave 2", 4)]);
}

#[test]
fn a_player_cannot_take_the_names_the_game_saves_under() {
    for name in ["Autosave 1", "quicksave"] {
        let mut table = opened(&format!("reserved-{name}"));
        table.key(Key::F10);
        table.harness.get_by_label("Name").click();
        table.draw();
        table.harness.get_by_label("Name").type_text(name);
        table.settle();
        assert!(table.reads("The game uses that name for its own saves."));
        assert!(table.disabled("Save game"));
    }
}

#[test]
fn the_warning_that_nothing_is_saved_stays() {
    let folder = fresh_folder("unwritable");
    fs::create_dir_all(folder.parent().unwrap()).unwrap();
    fs::write(&folder, "a file, not a folder").unwrap();
    let mut table = Table::open(folder.clone(), LAPTOP);
    for _ in 0..3 {
        assert!(table.reads("Saving is off."));
        table.key_with(Modifiers::SHIFT, Key::Enter);
    }
    fs::remove_file(folder).unwrap();
}

#[test]
fn input_during_an_order_waits_for_it_and_sees_its_result() {
    let mut table = opened("in-flight");
    table.select(Hands::Keyboard, START, SETTLER);
    for key in [Key::F, Key::F5, Key::Num1, Key::Num2] {
        table.gesture(Gesture::Key(Modifiers::NONE, key));
    }
    let answered = table.settle();
    assert!(matches!(answered[1], Command::Save(_)), "{answered:?}");
    let view = table.app().view();
    assert_eq!(
        view.city(CityId(1)).unwrap().queue,
        ["worker", "storehouse"]
    );
    let quick = Session::load(&table.folder.join("quicksave.json"), RULES).unwrap();
    assert_eq!(quick.world().observe().cities.len(), 1);
}

#[test]
fn refused_input_during_a_rival_turn_says_why() {
    let mut table = with_capital("wait");
    table.select(Hands::Keyboard, START, WARRIOR);
    for key in [Key::S, Key::F5, Key::M] {
        table.gesture(Gesture::Key(Modifiers::SHIFT, Key::Enter));
        table.draw();
        table.gesture(Gesture::Key(Modifiers::NONE, key));
        table.draw();
        assert!(table.reads("Rivals are moving. Try again on your turn."));
        assert_eq!(table.settle(), [Command::Play(Order::EndTurn)]);
        assert_eq!(table.app().notice(), None);
        assert!(table.has_button("Skip this turn"));
    }
}

fn reopened(name: &str, game: &Session) -> Table {
    let folder = fresh_folder(name);
    fs::create_dir_all(&folder).unwrap();
    game.save(&folder.join("quicksave.json")).unwrap();
    let mut table = Table::open(folder, LAPTOP);
    table.key(Key::F9);
    table
}

#[test]
fn a_walk_that_stops_at_once_says_why_and_drops_what_was_waiting() {
    let at = |column: u16| Hex { column, row: 0 };
    let unit = |owner, id, at| UnitDefinition {
        id: UnitId(id),
        owner,
        kind: UnitKind::Warrior,
        at,
    };
    let rival = ActorId(2);
    let mut world: WorldDefinition = serde_json::from_value(serde_json::json!({
        "map": {"columns": 12, "rows": 1, "tiles": [{"at": at(3), "terrain": "hill"}]},
        "city_center": {}, "buildings": [], "rivals": [{"actor": rival}],
        "settler": {"id": 1, "at": at(0)}
    }))
    .unwrap();
    world.units = vec![unit(HUMAN, 2, at(2)), unit(rival, 1, at(5))];
    let mut game = Session::new(world, RULES).unwrap();
    let go = |unit, path: &[u16]| Order::Move {
        unit: UnitId(unit),
        path: path.iter().copied().map(at).collect(),
    };
    game.play(HUMAN, &go(2, &[1, 0])).unwrap();
    game.play(HUMAN, &Order::EndTurn).unwrap();
    game.play(rival, &go(1, &[4, 3])).unwrap();
    game.play(rival, &Order::EndTurn).unwrap();

    let mut table = reopened("silent-stop", &game);
    table.select(Hands::Keyboard, at(0), WARRIOR);
    table.point(Hands::Keyboard, at(8));
    table.gesture(Gesture::Key(Modifiers::NONE, Key::M));
    table.gesture(Gesture::Key(Modifiers::SHIFT, Key::Enter));
    let answered = table.settle();
    assert!(
        matches!(answered[..], [Command::Instruct(_)]),
        "{answered:?}"
    );
    assert_eq!(table.app().view().unit(UnitId(2)).unwrap().at, at(2));
    let notice = "Stopped. Column 3, row 0 is occupied. What you did next was not used.";
    assert_eq!(table.app().notice(), Some(notice));
}

fn first_round_with(ready: impl Fn(&Observation) -> bool) -> Session {
    let rounds = (1..=LAST_ROUND).map(played_to);
    let mut games = rounds.filter(|game| ready(&game.world().observe()));
    games.next().expect("the opening reaches this state")
}

#[test]
fn a_settler_waiting_for_citizens_never_blocks_the_queue() {
    let game = first_round_with(|seen| seen.cities.iter().any(|city| city.population == 4));
    let mut table = reopened("waiting-settler", &game);
    let seen = &table.app().view().observation;
    let city = seen.cities.iter().find(|city| city.population == 4);
    let (id, at) = city.map(|city| (city.city, city.at)).unwrap();
    let queue = ["settler", "settler"].map(String::from).to_vec();
    table.give(Hands::Keyboard, &Order::SetProduction { city: id, queue });
    let waits = |table: &Table| {
        let city = table.app().view().city(id).unwrap();
        city.population < 4 && city.queue == ["settler"]
    };
    while !waits(&table) {
        table.key_with(Modifiers::SHIFT, Key::Enter);
    }
    table.select(Hands::Pointer, at, Selection::City(id));
    table.push("Add Worker");
    assert_eq!(table.app().notice(), None);
    table.push("Make Worker first");
    let queue = &table.app().view().city(id).unwrap().queue;
    assert_eq!(*queue, ["worker", "settler"]);
    assert!(table.reads("Settler: Needs four citizens."));
}

#[test]
fn estimates_of_one_turn_come_true_and_longer_ones_do_not() {
    let mut game = headless();
    let mut memory = Memory::default();
    let book = game.world().rulebook().clone();
    let (mut soon, mut full) = (0, 0);
    while game.world().round() < 2 * LAST_ROUND {
        let before = game.world().observe();
        let decision = Turn::new(&mut memory).next(&before, &book);
        let committed = game.play(HUMAN, &decision.order).unwrap();
        if decision.order != Order::EndTurn {
            continue;
        }
        let mut events = committed.events.iter();
        let settled = events.find_map(|event| match event {
            Outcome::Settled(accounts) => Some(accounts),
            _ => None,
        });
        for report in &settled.unwrap().cities {
            let cities = &mut before.cities.iter();
            let city = cities.find(|city| city.city == report.city).unwrap();
            let made = city.queue.first();
            let finish = made.and_then(|id| book.turns_to_finish(city, id));
            let trained_settler = report.completed.as_deref() == Some("settler");
            let grew = report.population + u32::from(trained_settler) > city.population;
            let context = format!("round {} city {:?}", before.round, city.city);
            assert_eq!(finish == Some(1), report.completed.is_some(), "{context}");
            assert_eq!(city.turns_to_grow() == Some(1), grew, "{context}");
            let claim = before.turns_to_claim(city);
            assert_eq!(claim == Some(1), report.claimed.is_some(), "{context}");
            soon += usize::from(grew) + usize::from(report.claimed.is_some());
            full += usize::from(claim.is_none());
        }
    }
    assert!(
        soon > 20 && full > 0,
        "{soon} came true, {full} without land"
    );
}

#[test]
fn an_improvement_key_explains_what_this_hex_is_missing() {
    let hill = Hex { column: 1, row: 1 };
    let ready = |unit: &&Unit| unit.kind == UnitKind::Worker && unit.movement > 0;
    let game = first_round_with(|seen| {
        let owned = seen
            .cities
            .iter()
            .any(|city| city.territory.contains(&hill));
        owned
            && !seen.effects.has("stone_cutting")
            && seen.map.units.iter().any(|unit| ready(&unit))
    });
    let mut table = reopened("no-mine", &game);
    let worker = *table
        .app()
        .view()
        .observation
        .map
        .units
        .iter()
        .find(ready)
        .unwrap();
    while table.app().view().unit(worker.id).unwrap().at != hill {
        let map = &table.app().view().observation.map;
        let unit = *map.units.iter().find(|unit| unit.id == worker.id).unwrap();
        let path = map.journeys(unit).steps_this_turn(hill);
        let unit = unit.id;
        table.give(Hands::Keyboard, &Order::Move { unit, path });
    }
    table.select(Hands::Keyboard, hill, Selection::Unit(worker.id));
    table.key(Key::I);
    assert_eq!(table.app().notice(), Some("Needs Stone cutting."));
}

#[test]
fn a_failed_quick_save_is_reported_and_stops_what_was_waiting_behind_it() {
    let mut table = opened("unsaved");
    fs::create_dir(table.folder.join("quicksave.json")).unwrap();
    table.select(Hands::Keyboard, START, SETTLER);
    for key in [Key::F, Key::F5, Key::Num1] {
        table.gesture(Gesture::Key(Modifiers::NONE, key));
    }
    table.settle();
    assert!(table.reads("Not saved."));
    assert!(table.reads("What you did next was not used."));
    let city = table.app().view().city(CityId(1)).unwrap();
    assert_eq!(city.queue, [""; 0]);
    table.key(Key::Num1);
    assert!(!table.reads("Not saved."));
}

fn click_without_waiting(table: &mut Table, name: &str) {
    let at = table.button(name).center();
    table.gesture(Gesture::Point(at));
    table.gesture(Gesture::Button(PointerButton::Primary, true));
    table.gesture(Gesture::Button(PointerButton::Primary, false));
    table.draw();
}

#[test]
fn hurried_queue_changes_act_on_the_item_that_was_pointed_at() {
    let queue = ["worker", "storehouse", "workshop"].map(String::from);
    let hurried = |name: &str, buttons: [&str; 2]| {
        let mut table = with_capital(name);
        let city = CityId(1);
        let order = Order::SetProduction {
            city,
            queue: queue.to_vec(),
        };
        table.give(Hands::Pointer, &order);
        table.select(Hands::Keyboard, START, CAPITAL);
        for button in buttons {
            click_without_waiting(&mut table, button);
        }
        table.settle();
        table.app().view().city(city).unwrap().queue.clone()
    };
    let removed = hurried("remove-two", ["Remove Worker", "Remove Storehouse"]);
    assert_eq!(removed, ["workshop"]);
    let raised = hurried(
        "raise-two",
        ["Make Workshop first", "Make Storehouse first"],
    );
    assert_eq!(raised, ["storehouse", "workshop", "worker"]);
}

#[test]
fn a_number_adds_what_it_stood_for_when_it_was_pressed() {
    let mut table = with_capital("numbers");
    for key in [Key::Num2, Key::Num3] {
        table.gesture(Gesture::Key(Modifiers::NONE, key));
        table.draw();
    }
    table.settle();
    let queue = &table.app().view().city(CityId(1)).unwrap().queue;
    assert_eq!(*queue, ["storehouse", "workshop"]);
}

#[test]
fn a_citizen_is_placed_and_given_back_by_the_same_key_and_the_same_button() {
    let (city, tile) = (CityId(1), Hex { column: 3, row: 4 });
    let home = Hex { column: 4, row: 2 };
    let place = Order::LockCitizen { city, tile };
    let give_back = Order::ReleaseCitizen { city, tile };
    for hands in [Hands::Pointer, Hands::Keyboard] {
        let mut table = with_capital(&format!("citizen-{hands:?}"));
        table.push("Add Storehouse");
        table.select(Hands::Keyboard, START, CAPITAL);
        let reads = |table: &Table, lines: &[&str]| {
            for line in lines {
                assert!(table.reads(line), "{hands:?}: {line}");
            }
        };
        let worked = |table: &Table| table.app().view().city(city).unwrap().worked_tiles.clone();
        let act = |table: &mut Table, button: &str| match hands {
            Hands::Pointer => table.push(button),
            Hands::Keyboard => table.key(Key::W),
        };
        assert_eq!(worked(&table), [home]);

        table.point(hands, home);
        reads(&table, &["Keeps the citizen here. Yields stay the same."]);
        table.point(hands, tile);
        let before = [
            "Takes the citizen from column 4, row 2.",
            "−1 food, +1 production.",
            "Growth: 4 turns, was 3 turns.",
            "Storehouse: 6 turns, was 8 turns.",
        ];
        reads(&table, &before);
        let answered = act(&mut table, "Work this hex");
        assert_eq!(answered, [Command::Play(place.clone())]);
        assert_eq!(worked(&table), [tile]);
        let after = [
            "0 of 12 food, grows in 4 turns",
            "Storehouse: 0 of 16, done in 6 turns",
            "Sends the citizen to column 4, row 2.",
            "+1 food, −1 production.",
            "Growth: 3 turns, was 4 turns.",
            "Storehouse: 8 turns, was 6 turns.",
        ];
        reads(&table, &after);
        assert!(!table.has_button("Work this hex"));
        let answered = act(&mut table, "Release this citizen");
        assert_eq!(answered, [Command::Play(give_back.clone())]);
        assert_eq!(worked(&table), [home]);
        reads(&table, &before);

        table.point(hands, home);
        act(&mut table, "Work this hex");
        let stays = "The governor keeps the citizen here for now. Yields stay the same.";
        reads(&table, &[stays]);
    }
}

#[test]
fn a_hurried_second_press_never_undoes_the_first() {
    let mut table = with_capital("press-twice");
    let (city, tile) = (CityId(1), Hex { column: 3, row: 4 });
    table.point(Hands::Keyboard, tile);
    let twice = |table: &mut Table| {
        for _ in 0..2 {
            table.gesture(Gesture::Key(Modifiers::NONE, Key::W));
        }
        table.settle()
    };
    let locked = Command::Play(Order::LockCitizen { city, tile });
    assert_eq!(twice(&mut table), [locked.clone(), locked]);
    let notice = "Column 3, row 4 is already locked.";
    assert_eq!(table.app().notice(), Some(notice));
    let released = Command::Play(Order::ReleaseCitizen { city, tile });
    assert_eq!(twice(&mut table), [released.clone(), released]);
    let notice = "Column 3, row 4 is not locked.";
    assert_eq!(table.app().notice(), Some(notice));
}

#[test]
fn a_click_during_a_save_says_why_nothing_happened() {
    let mut table = with_capital("click-while-saving");
    table.gesture(Gesture::Key(Modifiers::NONE, Key::F5));
    table.draw();
    click_without_waiting(&mut table, "Add Worker");
    assert!(table.reads("The game is being saved. Try again in a moment."));
    assert!(matches!(table.settle()[..], [Command::Save(_)]));
}

fn button_event(at: Pos2, button: PointerButton, pressed: bool, modifiers: Modifiers) -> Event {
    Event::PointerButton {
        pos: at,
        button,
        pressed,
        modifiers,
    }
}

#[test]
fn a_hurried_click_counts_where_it_was_made() {
    let mut table = opened("click-and-go");
    table.select(Hands::Keyboard, START, WARRIOR);
    let place = table.app().projection();
    let clicked = Hex { column: 3, row: 4 };
    let [at, away] = [clicked, Hex { column: 4, row: 5 }].map(|hex| place.center_of(hex));
    let events = |button| {
        [
            Event::PointerMoved(at),
            button_event(at, button, true, Modifiers::NONE),
            button_event(at, button, false, Modifiers::NONE),
            Event::PointerMoved(away),
        ]
    };
    let answered = within_one_frame(&mut table, events(PointerButton::Secondary));
    let [Command::Play(Order::Move { path, .. })] = &answered[..] else {
        panic!("{answered:?}");
    };
    assert_eq!(path.last(), Some(&clicked));
    table.point(Hands::Keyboard, START);
    within_one_frame(&mut table, events(PointerButton::Primary));
    assert_eq!(table.app().cursor(), clicked);
}

#[test]
fn a_hurried_shift_click_still_adds_to_the_research_queue() {
    let mut table = with_capital("shift-and-go");
    let queue = ["furrows", "canals"].map(String::from).to_vec();
    table.give(Hands::Pointer, &Order::SetResearch { queue });
    if !table.has_button("Tallies") {
        table.key(Key::T);
    }
    let at = table.button("Tallies").center();
    let events = [
        Event::PointerMoved(at),
        Event::ModifiersChanged(Modifiers::SHIFT),
        button_event(at, PointerButton::Primary, true, Modifiers::SHIFT),
        button_event(at, PointerButton::Primary, false, Modifiers::SHIFT),
        Event::ModifiersChanged(Modifiers::NONE),
    ];
    within_one_frame(&mut table, events);
    let queue = &table.app().view().observation.research.queue;
    assert_eq!(*queue, ["furrows", "canals", "tallies"]);
}

fn within_one_frame(table: &mut Table, events: impl IntoIterator<Item = Event>) -> Vec<Command> {
    table.harness.input_mut().events.extend(events);
    table.harness.run();
    table.settle()
}

fn press_within_one_frame(table: &mut Table, keys: &[Key]) -> Vec<Command> {
    let presses = keys.iter().flat_map(|&key| {
        [true, false].map(|pressed| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        })
    });
    within_one_frame(table, presses)
}

#[test]
fn hurried_keys_do_what_the_same_keys_do_slowly() {
    let hurried = [
        vec![Key::Space, Key::Tab, Key::Tab, Key::Tab],
        vec![Key::Tab, Key::Enter],
        vec![Key::Tab, Key::Enter, Key::Tab, Key::Tab, Key::Escape],
        vec![Key::Enter, Key::Tab, Key::Tab],
    ];
    for (index, keys) in hurried.iter().enumerate() {
        let open = |pace: &str| {
            let mut table = with_capital(&format!("{pace}-{index}"));
            table.point(Hands::Keyboard, START);
            table
        };
        let (mut slow, mut fast) = (open("slow"), open("fast"));
        let expected: Vec<_> = keys.iter().flat_map(|&key| slow.key(key)).collect();
        let answered = press_within_one_frame(&mut fast, keys);
        assert_eq!(answered, expected, "{keys:?}");
        assert_eq!(fast.focused(), slow.focused(), "{keys:?}");
        assert_eq!(fast.buttons(), slow.buttons(), "{keys:?}");
        assert_eq!(fast.app().selection(), slow.app().selection(), "{keys:?}");
    }
}

#[test]
fn a_route_out_of_sight_says_it_may_change() {
    let mut table = opened("fog-route");
    table.select(Hands::Keyboard, START, WARRIOR);
    table.point(Hands::Keyboard, Hex { column: 4, row: 4 });
    assert!(table.reads("Reached this turn."));
    table.point(Hands::Keyboard, Hex { column: 9, row: 6 });
    assert!(table.reads("The way is partly out of sight."));
}

#[test]
fn a_new_game_keeps_the_last_autosave() {
    let folder = fresh_folder("restart");
    for game in 1..=2 {
        let mut table = Table::open(folder.clone(), LAPTOP);
        assert_eq!(table.has_button("Continue an earlier game"), game == 2);
        assert!(!folder.join(format!("autosave {game}.json")).exists());
        table.key_with(Modifiers::SHIFT, Key::Enter);
        assert!(folder.join(format!("autosave {game}.json")).exists());
    }
}

#[test]
fn research_goals_bring_what_they_need_and_shift_adds_another() {
    let mut table = with_capital("goals");
    table.key(Key::T);
    table.push("Canals");
    let queue = |table: &Table| {
        let research = &table.app().view().observation.research;
        research
            .queue
            .iter()
            .map(|id| title(id))
            .collect::<Vec<_>>()
    };
    let first = queue(&table);
    assert_eq!(first.last().unwrap(), "Canals");
    assert!(first.len() > 1, "{first:?}");
    table
        .harness
        .event(Event::ModifiersChanged(Modifiers::SHIFT));
    table.push("Tallies");
    let both = queue(&table);
    assert_eq!(both[..first.len()], first);
    assert_eq!(both.last().unwrap(), "Tallies");
}
