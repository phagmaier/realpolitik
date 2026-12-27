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
use std::time::{Duration, SystemTime};

use desktop::{Command, SHIPPED_RULES, Selection};
use eframe::egui::{Key, Modifiers, PointerButton, Rect, Vec2, vec2};
use serde_json::{Value, json};
use session::Session;
use sim::{ActorId, Hex, Order, WorldDefinition};
use table::{Hands, RULES, Table, fresh_folder, opening, overlapping};
use window::Gesture;

const LAPTOP: Vec2 = vec2(1128.0, 752.0);
const MONITOR: Vec2 = vec2(1920.0, 1080.0);
const SMALLEST: Vec2 = vec2(960.0, 640.0);
const BOTH: [Hands; 2] = [Hands::Pointer, Hands::Keyboard];
const START: &str = "Start a new game";
const SMALLEST_TEXT: f32 = 13.0;
const TWO_LUXURIES: &str = "two kinds of luxury";

fn enter_seed(table: &mut Table, hands: Hands, seed: &str) {
    match hands {
        Hands::Pointer => {
            let field = table.field("Seed");
            table.click(field.center());
        }
        Hands::Keyboard => table.tab_to_field("Seed"),
    }
    table.type_text("Seed", seed);
}

fn begin(table: &mut Table, hands: Hands) -> Vec<Command> {
    match hands {
        Hands::Pointer => table.push(START),
        Hands::Keyboard => table.key(Key::Enter),
    }
}

fn shows(table: &Table, seed: u64) {
    let plain = Session::campaign(SHIPPED_RULES, seed).unwrap();
    let shown = table.app().view();
    assert_eq!(shown.observation, plain.world().observe());
    assert_eq!(shown.seed, seed);
    assert_eq!(shown.unresolved, plain.world().unresolved_decisions());
}

fn written(table: &Table) -> Vec<u8> {
    let path = table.folder.with_extension("compared");
    table.session().save(&path).unwrap();
    fs::read(path).unwrap()
}

#[test]
fn a_campaign_starts_by_pointer_and_by_keyboard() {
    for (hands, seed) in BOTH.into_iter().zip([7, 40]) {
        let folder = fresh_folder(&format!("setup-{hands:?}"));
        let mut table = Table::setting_up(SHIPPED_RULES, folder.clone(), LAPTOP);
        assert!(!table.is_playing());
        enter_seed(&mut table, hands, &seed.to_string());
        assert_eq!(begin(&mut table, hands), [Command::Start { seed }]);
        shows(&table, seed);
        table.end_turn(hands);
        assert_eq!(table.app().view().observation.round, 2);
        let mut plain = Session::campaign(SHIPPED_RULES, seed).unwrap();
        plain.play(ActorId(1), &Order::EndTurn).unwrap();
        assert_eq!(table.app().view().observation, plain.world().observe());
        let kept = Session::load(&folder.join("autosave 1.json"), SHIPPED_RULES).unwrap();
        assert_eq!(kept.world().observe(), plain.world().observe());
    }
}

#[test]
fn an_empty_seed_picks_a_different_world_each_time() {
    let mut seeds = Vec::new();
    for hands in BOTH {
        let folder = fresh_folder(&format!("setup-any-{hands:?}"));
        let mut table = Table::setting_up(SHIPPED_RULES, folder, LAPTOP);
        let started = begin(&mut table, hands);
        let seed = table.app().view().seed;
        assert_eq!(started, [Command::Start { seed }]);
        table.key(Key::F10);
        assert!(table.reads(&format!("Its world has seed {seed}.")));
        seeds.push(seed);
    }
    assert_ne!(seeds[0], seeds[1]);
}

#[test]
fn a_seed_that_is_no_number_starts_nothing() {
    for (hands, bad) in BOTH.into_iter().zip(["Tyre", "-3"]) {
        let folder = fresh_folder(&format!("setup-seed-{hands:?}"));
        let mut table = Table::setting_up(RULES, folder, LAPTOP);
        enter_seed(&mut table, hands, bad);
        assert!(table.disabled(START));
        assert_eq!(table.key(Key::Enter), []);
        assert_eq!(table.key(Key::Enter), []);
        assert!(table.reads("A seed is a whole number"));
        assert!(!table.is_playing());

        table.start(opening(RULES));
        table.key(Key::F10);
        enter_seed(&mut table, hands, bad);
        assert!(table.disabled(START));
        assert_eq!(table.key(Key::Enter), []);
        assert!(table.reads("A seed is a whole number"));
    }
}

#[test]
fn a_failed_setup_leaves_the_current_game_alone() {
    for hands in BOTH {
        let folder = fresh_folder(&format!("setup-fails-{hands:?}"));
        let mut table = Table::setting_up(RULES, folder.clone(), LAPTOP);
        enter_seed(&mut table, hands, "7");
        assert_eq!(begin(&mut table, hands), [Command::Start { seed: 7 }]);
        assert!(!table.is_playing());
        assert!(table.reads("Not started.") && table.reads(TWO_LUXURIES));
        assert!(!table.disabled(START), "another try is possible");

        table.start(opening(RULES));
        table.end_turn(hands);
        table.key(Key::Escape);
        let before = written(&table);
        table.key(Key::F10);
        enter_seed(&mut table, hands, "7");
        assert_eq!(begin(&mut table, hands), [Command::Start { seed: 7 }]);
        let notice = table.app().notice().unwrap();
        assert!(notice.starts_with("Not started, so your game is unchanged."));
        assert!(notice.contains(TWO_LUXURIES), "{notice}");
        assert_eq!(written(&table), before);
        table.key(Key::Escape);
        table.end_turn(hands);
        assert_eq!(table.app().view().observation.round, 3);
        assert!(!folder.join("autosave 2.json").exists());
    }
}

#[test]
fn a_second_game_in_the_same_window_keeps_the_first_ones_autosave() {
    for hands in BOTH {
        let folder = fresh_folder(&format!("setup-again-{hands:?}"));
        let mut table = Table::setting_up(SHIPPED_RULES, folder.clone(), LAPTOP);
        table.start(Session::campaign(SHIPPED_RULES, 7).unwrap());
        table.key(Key::Y);
        for _ in 0..2 {
            table.end_turn(hands);
        }
        match hands {
            Hands::Pointer => table.push("Games"),
            Hands::Keyboard => table.key(Key::F10),
        };
        enter_seed(&mut table, hands, "40");
        assert_eq!(begin(&mut table, hands), [Command::Start { seed: 40 }]);
        shows(&table, 40);
        assert!(!folder.join("autosave 2.json").exists());
        table.end_turn(hands);
        let round = |slot: u32| {
            let path = folder.join(format!("autosave {slot}.json"));
            let game = Session::load(&path, SHIPPED_RULES).unwrap();
            (game.seed(), game.world().round())
        };
        assert_eq!((round(1), round(2)), ((7, 3), (40, 2)));
    }
}

#[test]
fn a_new_game_never_takes_the_autosave_just_loaded() {
    let folder = fresh_folder("setup-full");
    fs::create_dir_all(&folder).unwrap();
    let path = |slot: u32| folder.join(format!("autosave {slot}.json"));
    let game = Session::campaign(SHIPPED_RULES, 7).unwrap();
    let now = SystemTime::now();
    for slot in 1..=10 {
        game.save(&path(slot)).unwrap();
        let file = fs::File::options().write(true).open(path(slot)).unwrap();
        let age = Duration::from_secs(u64::from(20 - slot) * 3600);
        file.set_modified(now - age).unwrap();
    }
    let mut table = Table::setting_up(SHIPPED_RULES, folder.clone(), LAPTOP);
    table.push("Load Autosave 1");
    table.key(Key::F10);
    enter_seed(&mut table, Hands::Pointer, "40");
    begin(&mut table, Hands::Pointer);
    shows(&table, 40);
    table.end_turn(Hands::Pointer);
    let seed = |slot| Session::load(&path(slot), SHIPPED_RULES).unwrap().seed();
    let seeds: Vec<_> = (1..=10).map(seed).collect();
    assert_eq!(seeds, [7, 40, 7, 7, 7, 7, 7, 7, 7, 7]);
}

#[test]
fn another_game_does_not_offer_to_replace_the_last_ones_save() {
    let folder = fresh_folder("setup-name");
    let mut table = Table::setting_up(SHIPPED_RULES, folder.clone(), LAPTOP);
    table.start(Session::campaign(SHIPPED_RULES, 7).unwrap());
    let name_it = |table: &mut Table| {
        let field = table.field("Name");
        table.click(field.center());
        table.type_text("Name", "Rome");
    };
    table.key(Key::F10);
    name_it(&mut table);
    table.push("Save game");
    assert!(table.has_button("Replace this save"));

    enter_seed(&mut table, Hands::Pointer, "40");
    begin(&mut table, Hands::Pointer);
    table.key(Key::F10);
    assert!(!table.has_button("Replace this save"));

    name_it(&mut table);
    assert!(table.has_button("Replace this save"));
    table.push("Load Rome");
    table.key(Key::F10);
    assert!(!table.has_button("Replace this save"));
}

#[test]
fn a_saved_game_opens_from_the_setup_screen() {
    let folder = fresh_folder("setup-load");
    fs::create_dir_all(&folder).unwrap();
    let mut game = opening(RULES);
    game.play(ActorId(1), &Order::EndTurn).unwrap();
    game.save(&folder.join("quicksave.json")).unwrap();
    fs::write(folder.join("Broken.json"), "{").unwrap();
    let open = || Table::setting_up(RULES, folder.clone(), LAPTOP);

    let mut table = open();
    table.push("Load Broken");
    assert!(!table.is_playing());
    assert!(table.reads("Not loaded."));
    table.push("Load Quicksave");
    assert_eq!(table.app().view().observation, game.world().observe());

    let mut table = open();
    table.key(Key::F9);
    assert_eq!(table.app().view().observation, game.world().observe());

    let mut table = open();
    table.tab_to("Load Quicksave");
    table.key(Key::Enter);
    assert_eq!(table.app().view().observation, game.world().observe());
}

#[test]
fn nothing_else_happens_while_a_world_is_made() {
    let folder = fresh_folder("setup-busy");
    fs::create_dir_all(&folder).unwrap();
    opening(SHIPPED_RULES)
        .save(&folder.join("quicksave.json"))
        .unwrap();
    let mut table = Table::setting_up(SHIPPED_RULES, folder, LAPTOP);
    let start = table.button(START).center();
    let load = table.button("Load Quicksave").center();
    let hurried = |table: &mut Table, first: Gesture| {
        let mut press = |gesture| {
            table.gesture(gesture);
            table.draw();
        };
        press(first);
        for key in [Key::Enter, Key::F9, Key::F5] {
            press(Gesture::Key(Modifiers::NONE, key));
        }
    };
    hurried(&mut table, Gesture::Key(Modifiers::NONE, Key::Enter));
    assert!(table.disabled("Making the world…") && table.disabled("Load Quicksave"));
    for at in [start, load] {
        table.click_with(PointerButton::Primary, at);
        table.draw();
    }
    let answered = table.desk.answer_waiting();
    assert!(
        matches!(answered[..], [Command::Start { .. }]),
        "{answered:?}"
    );
    assert_eq!(table.settle(), []);

    let seed = table.app().view().seed;
    table.key(Key::F10);
    let start = table.button(START).center();
    table.gesture(Gesture::Point(start));
    for pressed in [true, false] {
        table.gesture(Gesture::Button(PointerButton::Primary, pressed));
    }
    table.draw();
    table.draw();
    hurried(&mut table, Gesture::Key(Modifiers::NONE, Key::S));
    let answered = table.desk.answer_waiting();
    assert!(
        matches!(answered[..], [Command::Start { .. }]),
        "{answered:?}"
    );
    assert_eq!(table.settle(), []);
    assert_ne!(table.app().view().seed, seed);
}

fn fits(table: &Table, context: &str) {
    let window = table.harness.ctx.content_rect();
    let mut texts = table.texts();
    texts.retain(|(_, rect)| rect.is_positive());
    for (text, rect) in &texts {
        assert!(
            rect.right() <= window.right(),
            "{context}: {text} at {rect}"
        );
    }
    let shown = table.painted();
    assert_eq!(overlapping(&shown), None, "{context}");
    assert!(table.smallest_text() >= SMALLEST_TEXT, "{context}");
    let start = table.button(START);
    assert!(
        window.shrink(10.0).contains_rect(start),
        "{context}: {start}"
    );
}

#[test]
fn the_setup_screens_fit_at_every_size() {
    for size in [LAPTOP, MONITOR, SMALLEST] {
        let name = format!("setup-fit-{}", size.x);
        let folder = fresh_folder(&name);
        fs::create_dir_all(&folder).unwrap();
        let game = opening(RULES);
        for slot in 1..=10 {
            game.save(&folder.join(format!("autosave {slot}.json")))
                .unwrap();
        }
        let mut table = Table::setting_up(RULES, folder, size);
        fits(&table, &name);
        let start = table.button(START);
        let middle = size.x / 2.0;
        assert!((start.center().x - middle).abs() < 1.0, "{name}: {start}");
        assert!(table.has_button("Load Autosave 1"));
        table.key(Key::Enter);
        assert!(table.reads(TWO_LUXURIES));
        fits(&table, &name);

        table.start(game);
        table.key(Key::F10);
        fits(&table, &name);
        table.key(Key::Tab);
        table.push(START);
        assert!(table.reads(TWO_LUXURIES));
        fits(&table, &name);
    }
}

fn beside_a_city_state() -> Session {
    let mut rules: Value = serde_json::from_str(RULES).unwrap();
    rules["entries"]["haven"] = json!({
        "source": {"city_state": {"name": "Haven", "sources": ["made up for this test"]}},
        "effects": []
    });
    let at = |column: u16| json!({"column": column, "row": 1});
    let road = (2..=10).map(|column| json!({"at": at(column), "road": "complete"}));
    let world: WorldDefinition = serde_json::from_value(json!({
        "map": {"columns": 13, "rows": 3, "tiles": road.collect::<Vec<_>>()},
        "city_center": {"food": 3, "production": 2, "science": 2},
        "buildings": [],
        "settler": {"id": 1, "at": {"column": 12, "row": 0}},
        "units": [
            {"owner": 1, "id": 2, "kind": "scout", "at": {"column": 6, "row": 0}},
            {"owner": 9, "id": 1, "kind": "worker", "at": {"column": 6, "row": 2}}
        ],
        "cities": [
            {"owner": 1, "at": at(1), "population": 6},
            {"owner": 1, "at": at(11)},
            {"owner": 9, "at": at(6), "population": 6}
        ],
        "city_states": [{"actor": 9, "identity": "haven"}]
    }))
    .unwrap();
    Session::new(world, &rules.to_string()).unwrap()
}

#[test]
fn a_city_state_is_never_called_an_empire() {
    let mut table = Table::setting_up(RULES, fresh_folder("setup-haven"), LAPTOP);
    table.start(beside_a_city_state());
    assert!(table.has_button("Met Haven, a city-state: worker"));
    assert!(table.has_button("Found the city of Haven"));
    let center = Hex { column: 6, row: 1 };
    let border = Hex { column: 5, row: 1 };
    table.point(Hands::Keyboard, center);
    assert!(table.reads("Haven, a city-state"));
    let place = table.app().projection();
    let around = Rect::from_center_size(place.center_of(center), Vec2::splat(place.radius * 4.0));
    let banner = table.painted_in(around);
    assert!(banner.contains(&"Haven".to_owned()) && banner.contains(&"City-state".to_owned()));
    table.point(Hands::Keyboard, Hex { column: 6, row: 2 });
    assert!(table.reads("Worker of Haven"));

    table.key(Key::N);
    table.point(Hands::Keyboard, border);
    assert!(table.reads("Belongs to Haven"));
    assert!(table.reads("Road of Haven"));
    assert!(table.reads("Open to everyone."));
    assert!(table.reads("If it is damaged"));
    let far = table.app().view().observation.cities[1].clone();
    table.select(Hands::Keyboard, far.at, Selection::City(far.city));
    assert!(table.reads("Its route costs"));
    for wrong in [
        "passage through",
        "closes it",
        "a city of Haven",
        "Unknown empire",
    ] {
        assert!(!table.reads(wrong), "{wrong}");
    }
}
