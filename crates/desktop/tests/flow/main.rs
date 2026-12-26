mod player;
#[allow(dead_code)]
#[path = "../first_cities/table.rs"]
mod table;
#[allow(dead_code)]
#[path = "../first_cities/window.rs"]
mod window;

use std::fs;

use desktop::{Command, Selection};
use eframe::egui::{
    Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2, TouchPhase, Vec2,
    vec2,
};
use player::{Presses, Scouting, play_a_turn};
use rivals::Memory;
use session::Standing;
use sim::{Event as Outcome, Hex, Moves, Order, UnitId};
use table::{Hands, Table, fresh_folder, settings_beside};

const LAPTOP: Vec2 = vec2(1128.0, 752.0);
const LAST_ROUND: u32 = 60;
const FRAME: f32 = 1.0 / 60.0;
const FRAMES_WITHOUT_A_PRESS: usize = 18;
const TWO_SECONDS: usize = 120;
const START: Hex = Hex { column: 3, row: 3 };
const FAR: Hex = Hex { column: 9, row: 6 };
const SETTLER: Selection = Selection::Unit(UnitId(1));
const WARRIOR: Selection = Selection::Unit(UnitId(2));
const SCOUT: Selection = Selection::Unit(UnitId(3));
const STAY: &str = r#"{"move_on":false}"#;
const CHOICE: &str = "Move on to the next decision automatically";

fn at_sixty_frames(name: &str) -> Table {
    Table::open_at_pace(fresh_folder(name), LAPTOP, FRAME)
}

fn frames(table: &mut Table, count: usize) {
    for _ in 0..count {
        table.harness.step();
    }
}

fn commanded(command: &Command) -> UnitId {
    match command {
        Command::Play(Order::Move { unit, .. }) => *unit,
        Command::Instruct(instruction) => instruction.unit,
        other => panic!("{other:?} is not for a unit"),
    }
}

fn play_the_opening(name: &str, settings: &str, scouting: Scouting) -> Presses {
    let folder = fresh_folder(name);
    fs::write(settings_beside(&folder), settings).unwrap();
    let mut table = Table::open(folder, LAPTOP);
    let mut memory = Memory::default();
    let mut presses = Presses::default();
    while table.app().view().observation.round < LAST_ROUND {
        play_a_turn(&mut table, &mut memory, scouting, &mut presses);
    }
    assert_eq!(presses.total(), table.presses);
    presses
}

#[test]
fn moving_on_and_exploring_units_spare_the_player_presses() {
    let staying = play_the_opening("count-staying", STAY, Scouting::ByHand);
    let moving = play_the_opening("count-moving", "{}", Scouting::ByHand);
    let exploring = play_the_opening("count-exploring", "{}", Scouting::Left);
    for (name, presses) in [
        ("staying", &staying),
        ("moving on", &moving),
        ("moving on and exploring", &exploring),
    ] {
        let total = presses.total();
        let each = total as f32 / presses.ending_turns as f32;
        println!("{name}: {total} presses, {each:.1} a turn, {presses:?}");
    }
    assert_eq!(moving.orders, staying.orders);
    assert!(moving.asking_what_is_next * 2 < staying.asking_what_is_next);
    assert!(exploring.total() < moving.total());
}

fn right_click(table: &Table, at: Pos2) {
    for pressed in [true, false] {
        table.harness.event(Event::PointerButton {
            pos: at,
            button: PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
}

#[test]
fn a_second_press_always_goes_to_the_unit_that_was_shown() {
    let mut moved_on = 0;
    for reply_after in [0, 7, 30] {
        for press_after in 0..45 {
            for by_pointer in [true, false] {
                let mut table = at_sixty_frames("second-press");
                table.select(Hands::Keyboard, START, WARRIOR);
                table.bring_into_view(FAR);
                let far = table.app().projection().center_of(FAR);
                table.harness.event(Event::PointerMoved(far));
                table.harness.step();
                let order = |table: &mut Table| {
                    if by_pointer {
                        right_click(table, far);
                    } else {
                        table.harness.key_press(Key::Z);
                    }
                };
                order(&mut table);
                table.harness.step();
                let mut answered = Vec::new();
                for frame in 0..reply_after.max(press_after) {
                    if frame == reply_after {
                        answered.extend(table.desk.answer_waiting());
                    }
                    if frame < press_after {
                        table.harness.step();
                    }
                }
                let shown = table.app().selection();
                order(&mut table);
                table.harness.step();
                answered.extend(table.settle());
                let context = format!("{reply_after} {press_after} {by_pointer}");
                let given: Vec<_> = answered.iter().map(commanded).collect();
                let Selection::Unit(shown) = shown else {
                    panic!("{context}: {shown:?}")
                };
                assert_eq!(given[0], UnitId(2), "{context}");
                assert_eq!(given[1..], [shown], "{context}");
                if press_after < FRAMES_WITHOUT_A_PRESS - 2 {
                    assert_eq!(shown, UnitId(2), "{context}");
                }
                moved_on += usize::from(shown == UnitId(3));
            }
        }
    }
    assert!(moved_on > 50, "only {moved_on} second presses came later");
}

#[test]
fn a_hurried_double_click_on_a_button_never_reaches_the_next_unit() {
    for gap in 0..FRAMES_WITHOUT_A_PRESS - 4 {
        let mut table = at_sixty_frames("double-click");
        table.select(Hands::Keyboard, START, WARRIOR);
        let sleep = table.button("Sleep").center();
        table.click_with(PointerButton::Primary, sleep);
        table.harness.step();
        table.desk.answer_waiting();
        frames(&mut table, gap);
        table.click_with(PointerButton::Primary, sleep);
        table.settle();
        frames(&mut table, TWO_SECONDS);
        assert_eq!(table.app().selection(), WARRIOR, "{gap} frames");
        let ordered: Vec<_> = table.app().view().standing.keys().copied().collect();
        assert_eq!(ordered, [UnitId(2)], "{gap} frames");
    }
}

#[test]
fn it_goes_where_the_button_would_have_led() {
    let mut table = at_sixty_frames("next");
    table.key(Key::Enter);
    assert_eq!(table.app().selection(), SETTLER);
    table.key(Key::Enter);
    assert_eq!(table.app().selection(), WARRIOR);
    table.key(Key::Z);
    assert_eq!(table.app().selection(), WARRIOR);
    assert!(
        table.has_button("Give orders: Scout"),
        "not the settler passed over"
    );
    frames(&mut table, TWO_SECONDS);
    assert_eq!(table.app().selection(), SCOUT);
    let scout = table.app().view().unit(UnitId(3)).unwrap().at;
    assert_eq!(table.app().cursor(), scout);
    table.key(Key::M);
    assert!(table.reads("The unit is already there."));
    table.key(Key::S);
    frames(&mut table, TWO_SECONDS);
    assert_eq!(table.app().selection(), SETTLER);
    assert_eq!(table.app().notice(), None, "that was about the scout");
    table.key(Key::S);
    frames(&mut table, TWO_SECONDS);
    assert_eq!(table.app().selection(), SETTLER, "nothing else is waiting");
    assert!(table.has_button("End turn"));
}

#[test]
fn the_next_unit_does_not_inherit_the_focused_button() {
    let mut table = at_sixty_frames("focus");
    table.select(Hands::Keyboard, START, WARRIOR);
    table.tab_to("Sleep");
    table.key(Key::Enter);
    frames(&mut table, TWO_SECONDS);
    assert_eq!(table.app().selection(), SCOUT);
    assert_eq!(table.focused(), "");
    assert_eq!(table.key(Key::Enter), []);
    assert_eq!(table.app().selection(), SETTLER);
}

#[test]
fn an_order_given_while_dragging_the_map_leaves_the_view_alone() {
    let mut table = at_sixty_frames("drag");
    table.select(Hands::Keyboard, START, WARRIOR);
    let at = table.app().projection().center_of(START);
    table.gesture(window::Gesture::Point(at));
    table.gesture(window::Gesture::Button(PointerButton::Primary, true));
    table.gesture(window::Gesture::Point(at + vec2(40.0, 0.0)));
    table.key(Key::Z);
    frames(&mut table, TWO_SECONDS);
    assert_eq!(table.app().selection(), WARRIOR);
    assert_eq!(table.app().view().standing.len(), 1);
}

#[test]
fn a_hurried_chain_of_keys_ends_where_the_last_one_led() {
    let mut table = at_sixty_frames("chain");
    table.select(Hands::Keyboard, START, WARRIOR);
    table.point(Hands::Keyboard, FAR);
    for key in [Key::M, Key::Z, Key::Enter] {
        table.harness.key_press(key);
    }
    let answered = table.settle();
    let given: Vec<_> = answered.iter().map(commanded).collect();
    assert_eq!(given, [UnitId(2), UnitId(2)]);
    assert_eq!(table.app().selection(), SCOUT);
    frames(&mut table, TWO_SECONDS);
    assert_eq!(table.app().selection(), SCOUT);
}

type Look = (&'static str, fn(&mut Table));

const LOOKS: [Look; 12] = [
    ("arrow", |table| table.harness.key_press(Key::ArrowDown)),
    ("another hex", |table| {
        let at = table
            .app()
            .projection()
            .center_of(Hex { column: 5, row: 5 });
        table.click_with(PointerButton::Primary, at);
    }),
    ("held button", |table| {
        let at = table
            .app()
            .projection()
            .center_of(Hex { column: 5, row: 5 });
        table.gesture(window::Gesture::Point(at));
        table.gesture(window::Gesture::Button(PointerButton::Primary, true));
    }),
    ("pan by key", |table| {
        table
            .harness
            .key_press_modifiers(Modifiers::SHIFT, Key::ArrowLeft);
    }),
    ("zoom by key", |table| table.harness.key_press(Key::Minus)),
    ("scroll", |table| scroll(table, MouseWheelUnit::Point)),
    ("wheel", |table| scroll(table, MouseWheelUnit::Line)),
    ("pinch", |table| table.harness.event(Event::Zoom(1.1))),
    ("yields", |table| table.harness.key_press(Key::Y)),
    ("technology", |table| table.harness.key_press(Key::T)),
    ("focus", |table| table.harness.key_press(Key::Tab)),
    ("ledger", |table| {
        let gold = table.button("Empire gold").center();
        table.click_with(PointerButton::Primary, gold);
    }),
];

fn scroll(table: &Table, unit: MouseWheelUnit) {
    let at = table.app().projection().center_of(START);
    table.harness.event(Event::PointerMoved(at));
    table.harness.event(Event::MouseWheel {
        unit,
        delta: vec2(0.0, 2.0),
        phase: TouchPhase::Move,
        source: MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    });
}

#[test]
fn looking_around_never_moves_the_view() {
    let scene = |table: &Table| {
        let app = table.app();
        let place = app.projection();
        let corner = place.center_of(START);
        (app.selection(), app.cursor(), corner, place.radius)
    };
    for ordered in [true, false] {
        for (name, look) in LOOKS {
            let mut table = at_sixty_frames("looking");
            table.select(Hands::Keyboard, START, WARRIOR);
            if ordered {
                table.key(Key::Z);
            }
            look(&mut table);
            frames(&mut table, 2);
            let seen = scene(&table);
            frames(&mut table, TWO_SECONDS);
            assert_eq!(scene(&table), seen, "{name} after an order: {ordered}");
        }
    }
}

#[test]
fn a_unit_with_moves_left_or_a_canceled_order_keeps_the_selection() {
    let mut table = at_sixty_frames("still-busy");
    table.select(Hands::Keyboard, START, WARRIOR);
    table.point(Hands::Keyboard, Hex { column: 3, row: 4 });
    table.key(Key::M);
    frames(&mut table, TWO_SECONDS);
    assert_eq!(table.app().selection(), WARRIOR);
    assert!(table.app().view().unit(UnitId(2)).unwrap().movement > Moves::ZERO);

    table.bring_into_view(FAR);
    let far = table.app().projection().center_of(FAR);
    table.harness.event(Event::PointerMoved(far));
    right_click(&table, far);
    table.settle();
    frames(&mut table, TWO_SECONDS);
    assert_eq!(table.app().selection(), SCOUT);
    let warrior = *table.app().view().unit(UnitId(2)).unwrap();
    assert_eq!(warrior.movement, Moves::ZERO);
    table.select(Hands::Keyboard, warrior.at, WARRIOR);
    let walking = table.app().view().standing[&UnitId(2)];
    assert_eq!(walking, Standing::GoTo(FAR));
    table.key(Key::X);
    frames(&mut table, TWO_SECONDS);
    assert_eq!(table.app().selection(), WARRIOR);
}

#[test]
fn a_unit_whose_move_was_cut_short_stays_with_the_reason() {
    let mut table = at_sixty_frames("cut-short");
    let world = table.desk.session().world().clone();
    let map = world.map();
    let surprises = map.units.iter().flat_map(|unit| {
        let journeys = map.journeys(*unit);
        let near: Vec<_> = journeys
            .destinations()
            .filter(|(_, turns)| *turns == 0)
            .collect();
        near.into_iter()
            .map(move |(to, _)| (*unit, to, journeys.route(to)))
    });
    let spent = surprises.filter(|(unit, _, path)| {
        let order = Order::Move {
            unit: unit.id,
            path: path.clone(),
        };
        let events = world.clone().apply(&order).unwrap();
        matches!(
            events[..],
            [Outcome::Moved {
                stopped_before: Some(_),
                remaining: Moves::ZERO,
                ..
            }]
        )
    });
    let (unit, to, _) = { spent }.next().expect("a surprise that uses up a unit");
    table.select(Hands::Keyboard, unit.at, Selection::Unit(unit.id));
    table.point(Hands::Keyboard, to);
    table.key(Key::M);
    frames(&mut table, TWO_SECONDS);
    assert_eq!(table.app().selection(), Selection::Unit(unit.id));
    assert!(table.reads("could not be entered."));
}

#[test]
fn the_setting_survives_a_restart_and_never_enters_a_save() {
    for hands in [Hands::Pointer, Hands::Keyboard] {
        let folder = fresh_folder(&format!("setting-{hands:?}"));
        let toggle = |table: &mut Table| {
            table.key(Key::F2);
            match hands {
                Hands::Pointer => {
                    let at = table.texts().into_iter().find(|(text, _)| text == CHOICE);
                    table.click(at.unwrap().1.center());
                }
                Hands::Keyboard => {
                    table.tab_to(CHOICE);
                    table.key(Key::Space);
                    table.key(Key::Escape);
                }
            }
            table.key(Key::Escape);
        };
        let lands_on = |table: &mut Table| {
            table.select(Hands::Keyboard, START, WARRIOR);
            table.key(Key::Z);
            table.app().selection()
        };
        let open = || Table::open(folder.clone(), LAPTOP);
        assert_eq!(lands_on(&mut open()), SCOUT);
        let mut table = open();
        table.key(Key::F5);
        let quick = folder.join("quicksave.json");
        let saved = fs::read(&quick).unwrap();
        toggle(&mut table);
        table.key(Key::F5);
        assert!(fs::read(&quick).unwrap() == saved);
        assert_eq!(lands_on(&mut table), WARRIOR);
        let mut table = open();
        assert_eq!(lands_on(&mut table), WARRIOR);
        toggle(&mut table);
        assert_eq!(lands_on(&mut open()), SCOUT);
    }
}

#[test]
fn settings_that_cannot_be_read_give_way_to_the_usual_ones_and_say_so() {
    for damaged in ["", "{", "7", r#"{"move_on":"no"}"#] {
        let folder = fresh_folder("damaged-settings");
        let path = settings_beside(&folder);
        fs::write(&path, damaged).unwrap();
        let mut table = Table::open(folder.clone(), LAPTOP);
        let alert = "Your settings could not be read, so the usual ones apply.";
        assert!(table.reads(alert), "{damaged}");
        assert_eq!(fs::read_to_string(&path).unwrap(), damaged);
        table.select(Hands::Keyboard, START, WARRIOR);
        table.key(Key::Z);
        assert_eq!(table.app().selection(), SCOUT);
        let buttons = table.buttons();
        let (_, at) = buttons
            .iter()
            .find(|(name, _)| name.starts_with(alert))
            .unwrap();
        table.click(at.center());
        table.tab_to(CHOICE);
        table.key(Key::Space);
        assert!(!table.reads(alert), "choosing again writes a good file");
        assert_eq!(fs::read_to_string(&path).unwrap(), STAY);
        assert!(!Table::open(folder, LAPTOP).reads(alert));
    }
    let folder = fresh_folder("later-settings");
    fs::write(
        settings_beside(&folder),
        r#"{"motion":"short","move_on":false}"#,
    )
    .unwrap();
    let mut table = Table::open(folder, LAPTOP);
    table.select(Hands::Keyboard, START, WARRIOR);
    table.key(Key::Z);
    assert_eq!(table.app().selection(), WARRIOR);
}

#[test]
fn a_setting_that_cannot_be_kept_says_so_and_still_applies() {
    let folder = fresh_folder("unkept-settings");
    let mut table = Table::open(folder.clone(), LAPTOP);
    let path = settings_beside(&folder);
    fs::create_dir(&path).unwrap();
    table.key(Key::F2);
    table.tab_to(CHOICE);
    table.key(Key::Space);
    fs::remove_dir(&path).unwrap();
    assert!(table.reads("This lasts until you close the game."));
    table.key(Key::Escape);
    table.key(Key::Escape);
    table.select(Hands::Keyboard, START, WARRIOR);
    table.key(Key::Z);
    assert_eq!(table.app().selection(), WARRIOR);
}
