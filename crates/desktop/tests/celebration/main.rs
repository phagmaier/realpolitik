#[allow(dead_code)]
#[path = "../../../lab/tests/common/closed_pass.rs"]
mod closed_pass;
#[allow(dead_code)]
#[path = "../first_cities/measure.rs"]
mod measure;
#[allow(dead_code)]
#[path = "../first_cities/table.rs"]
mod table;
#[allow(dead_code)]
#[path = "../first_cities/window.rs"]
mod window;

use closed_pass::{A, B, edited_under, end_turn, fixture, give, grant, tile_of};
use desktop::Selection;
use eframe::egui::{Key, Vec2, vec2};
use measure::{Pair, measure, open_both_under};
use serde_json::{Value, json};
use session::Session;
use sim::{ActorId, Hex, Order};
use table::{Hands, RULES, Table, fresh_folder, overlapping};
use window::{LAPTOP, MONITOR};

const SIZES: [Vec2; 2] = [vec2(1128.0, 752.0), vec2(1920.0, 1080.0)];
const BAR: f32 = 40.0;
const HOME: Hex = Hex { column: 2, row: 2 };
const FAR: Hex = Hex { column: 8, row: 2 };
const PASS: Hex = Hex { column: 5, row: 2 };
const MINE: Hex = Hex { column: 1, row: 1 };

fn rules() -> String {
    let mut rules: Value = serde_json::from_str(RULES).unwrap();
    let entries = &mut rules["entries"];
    entries["unhappiness"] = json!({
        "source": {"happiness": {
            "rounds_between_censuses": 1000, "smallest_city": 100,
            "percent_of_median": 100, "percent_per_city": 0,
            "happy_in_capital": 5, "happy_per_luxury": 0,
            "slowdown_per_point": 2, "most_slowdown": 80, "yield_loss": 10
        }},
        "effects": []
    });
    entries["golden_age"] = json!({
        "source": {"golden_age": {
            "rounds": 10,
            "cost": {"first": 20, "more_each_time": 60, "percent_per_city": 5}
        }},
        "effects": [
            {"kind": {"yield": "production"}, "amount": {"percent": 20}},
            {"kind": {"yield": "gold"}, "amount": {"percent": 20}},
            {"kind": {"yield": "culture"}, "amount": {"percent": 20}}
        ]
    });
    entries["celebration"] = json!({
        "source": {"celebration": {"rounds": 10, "smallest_city": 5, "patience": 30}},
        "effects": [{"kind": {"stat": "growth"}, "amount": {"percent": 25}}]
    });
    rules.to_string()
}

fn prepared(rounds: u32, granted_in: Option<u32>) -> Session {
    let mut world = fixture()["world"].clone();
    for at in [MINE, Hex { column: 2, row: 1 }] {
        tile_of(&mut world, at)["resource"] = json!("silver");
    }
    world["passage_rights"] = json!([]);
    world["cities"][0]["population"] = json!(8);
    world["city_center"] = json!({"food": 20, "production": 10, "gold": 5});
    let mut game = Session::new(serde_json::from_value(world).unwrap(), &rules()).unwrap();
    for round in 1..=rounds {
        end_turn(&mut game);
        if granted_in == Some(round) {
            give(&mut game, &grant()).unwrap();
        }
        end_turn(&mut game);
    }
    game
}

fn table(name: &str, size: Vec2, game: Session) -> Table {
    let mut table = Table::open_under(&rules(), fresh_folder(name), size);
    table.start(game);
    table
}

fn shows(table: &Table, wanted: &[&str]) {
    let texts: Vec<_> = table.texts().into_iter().map(|(text, _)| text).collect();
    let mut lines = texts.windows(wanted.len());
    assert!(
        lines.any(|lines| lines == wanted),
        "{wanted:?} in {texts:?}"
    );
}

fn turns_in_the_bar(table: &Table) -> Option<String> {
    let mut bar = table.painted().into_iter();
    bar.find(|(text, rect)| {
        rect.top() < BAR && text.len() <= 2 && text.parse::<u8>().is_ok() && !text.starts_with('+')
    })
    .map(|(text, _)| text)
}

fn end_round(table: &mut Table) {
    table.end_turn(Hands::Keyboard);
    table.end_turn(Hands::Keyboard);
}

#[test]
fn the_score_opens_into_the_meter_and_the_bar_says_when_an_age_is_under_way() {
    for (index, size) in SIZES.into_iter().enumerate() {
        let mut table = table(&format!("age-{index}"), size, prepared(4, None));
        let seen = table.app().view().observation.clone();
        let age = seen.golden_age.unwrap();
        let turns = age.turns_to_next().unwrap();
        assert!(turns > 1, "{age:?}");
        table.push("Empire happiness");
        let [points, gain] = [
            format!("{} of 21", age.points),
            format!("+{}", age.each_turn),
        ];
        shows(&table, &["Next golden age", &points, "Each turn", &gain]);
        assert!(table.reads(&format!(
            "In {turns} turns, then 10 turns of +20% production"
        )));
        assert!(table.reads("Every further city adds 5% to the cost."));
        assert_eq!(overlapping(&table.painted()), None);
        table.key(Key::Escape);
        while table
            .app()
            .view()
            .observation
            .golden_age
            .unwrap()
            .turns_left
            == 0
        {
            assert_eq!(turns_in_the_bar(&table), None);
            end_round(&mut table);
        }
        assert_eq!(turns_in_the_bar(&table).as_deref(), Some("10"));
        let alert = "Golden age for 10 turns: +20% production, +20% gold, +20% culture";
        assert!(table.has_button(alert), "{:?}", table.buttons());
        assert_eq!(overlapping(&table.painted()), None);
        table.push("Empire happiness");
        shows(&table, &["Golden age: 10 turns left"]);
        assert_eq!(overlapping(&table.painted()), None);
        table.key(Key::Escape);
        table.select(Hands::Keyboard, HOME, Selection::City(A));
        table.push("City production");
        assert!(table.reads("Golden age"));
        assert!(table.reads("+20%"));
    }
}

#[test]
fn a_rich_empire_in_a_golden_age_still_fits_the_bar_of_a_small_window() {
    let mut rich = edited_under(&rules(), &prepared(1, None), |position| {
        let empire = &mut position["actors"][0]["empire"];
        empire["gold"] = json!(1_234_567_890_123_u64);
        empire["effects"]["acquired"]["golden_age"] = json!(3);
    })
    .unwrap();
    let queue = vec!["weights".to_owned()];
    let order = Order::SetResearch { queue };
    rich.play(ActorId(1), &order).unwrap();
    let mut table = table("rich", SIZES[0], rich);
    assert_eq!(turns_in_the_bar(&table).as_deref(), Some("10"));
    for _ in 0..3 {
        table.draw();
    }
    let bar = table.painted().into_iter();
    let bar: Vec<_> = bar.filter(|(_, rect)| rect.top() < BAR).collect();
    let place = |text: &str| bar.iter().find(|(it, _)| it.starts_with(text)).unwrap().1;
    let [research, round] = ["Furrows", "Round"].map(place);
    assert!(
        research.right() < round.left() && research.width() < 100.0,
        "{bar:?}"
    );
    assert_eq!(overlapping(&table.painted()), None);
}

#[test]
fn a_city_says_what_it_asks_for_and_what_would_bring_it() {
    for (index, size) in SIZES.into_iter().enumerate() {
        let mut table = table(&format!("wish-{index}"), size, prepared(2, None));
        table.select(Hands::Keyboard, FAR, Selection::City(B));
        shows(
            &table,
            &[
                "Asks for Silver until round 32",
                "It would bring 25% faster growth for 10 turns.",
                "Memphis has it. Connecting them would bring it here.",
            ],
        );
        assert_eq!(overlapping(&table.painted()), None);
        table.key(Key::Escape);
        table.point(Hands::Keyboard, MINE);
        assert!(table.reads("Oxyrynchus asks for it"));
        table.key(Key::N);
        table.point(Hands::Keyboard, PASS);
        assert!(table.reads("celebrates Silver"));
        assert_eq!(overlapping(&table.painted()), None);
    }
}

#[test]
fn a_celebration_shows_its_turns_and_what_it_adds_to_growth() {
    let mut table = table("party", SIZES[0], prepared(3, Some(3)));
    let alert = "Oxyrynchus celebrates Silver: faster growth for 10 turns";
    assert!(table.has_button(alert), "{:?}", table.buttons());
    table.select(Hands::Keyboard, FAR, Selection::City(B));
    let party = |turns| format!("25% faster growth for {turns} turns.");
    shows(&table, &["Celebrates Silver", &party(10)]);
    assert!(!table.reads("Asks for"));
    table.push("City food");
    let city = table.app().view().observation.cities[1].clone();
    let (faster, slowed) = city.growth_changes();
    let full = city.output.food - city.food_eaten();
    assert_eq!(faster.hundredths() * 4, full.hundredths());
    assert_eq!(city.food_surplus, full + faster - slowed);
    assert!(table.reads("Faster growth"));
    let before = city.celebration.unwrap();
    end_round(&mut table);
    table.select(Hands::Keyboard, FAR, Selection::City(B));
    shows(&table, &["Celebrates Silver", &party(9)]);
    let city = &table.app().view().observation.cities[1];
    assert_eq!(city.celebration, Some(before));
}

#[test]
#[ignore = "needs a graphics device and the window-check shell"]
fn rewards_are_legible_in_real_windows() {
    for (name, screen) in [("laptop", LAPTOP), ("monitor", MONITOR)] {
        let mut game = prepared(3, Some(3));
        while game
            .world()
            .observe()
            .golden_age
            .is_none_or(|age| age.turns_left == 0)
        {
            end_turn(&mut game);
            end_turn(&mut game);
        }
        let title = format!("celebration-{name}");
        let Pair {
            mut stage,
            mut table,
            ..
        } = open_both_under(&rules(), &title, &game, screen);
        measure(&stage, &mut table, &format!("{title}-bar"));
        table.push("Empire happiness");
        measure(&stage, &mut table, &format!("{title}-meter"));
        table.key(Key::Escape);
        table.select(Hands::Keyboard, FAR, Selection::City(B));
        measure(&stage, &mut table, &format!("{title}-city"));
        assert!(stage.close_game(), "the game closed cleanly");
    }
}
