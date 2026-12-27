#[allow(dead_code)]
mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use common::closed_pass::{B, end_turn, fixture, give, grant, withdraw};
use common::frontier::frontier;
use common::{RULES, SHIPPED};
use rivals::{Memory, Turn};
use serde_json::{Value, json};
use session::{News, Session};
use sim::{
    ActorId, BALANCED_SCORE, Cause, CityId, CityView, Content, Discontent, Hex, Order, Remedy,
    Settlement, WorldDefinition,
};

const HUMAN: ActorId = ActorId(1);
const CAPITAL: CityId = CityId(1);
const SECOND: CityId = CityId(2);

fn hex(column: u16, row: u16) -> Hex {
    Hex { column, row }
}

fn expectations() -> Value {
    json!({
        "rounds_between_censuses": 1, "smallest_city": 3,
        "percent_of_median": 100, "percent_per_city": 0,
        "happy_in_capital": 3, "happy_per_luxury": 1,
        "slowdown_per_point": 2, "most_slowdown": 80, "yield_loss": 10
    })
}

fn rules_with(edit: impl FnOnce(&mut Value)) -> String {
    let mut rules: Value = serde_json::from_str(RULES).unwrap();
    let entries = &mut rules["entries"];
    entries["unhappiness"] = json!({"source": {"happiness": expectations()}, "effects": []});
    let shipped: Value = serde_json::from_str(SHIPPED).unwrap();
    entries["venice"] = shipped["entries"]["venice"].clone();
    for (building, of) in ANSWERS.map(|(_, building, of)| (building, of)) {
        entries[building] = json!({
            "source": {"building": {"cost": 20}},
            "effects": [{"kind": {"yield": of}, "amount": {"flat": 8}}]
        });
    }
    entries["arena"] = json!({
        "source": {"building": {"cost": 60}},
        "effects": [{"kind": {"stat": "happiness"}, "amount": {"flat": 3}}]
    });
    edit(entries);
    rules.to_string()
}

fn tuned(change: Value) -> String {
    rules_with(|entries| {
        let rates = &mut entries["unhappiness"]["source"]["happiness"];
        for (field, value) in change.as_object().unwrap() {
            rates[field] = value.clone();
        }
    })
}

fn without_needs() -> String {
    tuned(json!({"smallest_city": 100}))
}

const ANSWERS: [(Cause, &str, &str); 4] = [
    (Cause::Distress, "granary", "food"),
    (Cause::Poverty, "bank", "gold"),
    (Cause::Illiteracy, "school", "science"),
    (Cause::Boredom, "theater", "culture"),
];

fn world(cities: Value) -> Value {
    json!({
        "map": {"columns": 20, "rows": 9, "tiles": []},
        "city_center": {"food": 8, "gold": 8, "science": 8, "culture": 8},
        "buildings": [],
        "settler": {"id": 1, "at": hex(0, 8)},
        "rivals": [{"actor": 2, "computer": false}],
        "units": [{"owner": 2, "id": 1, "kind": "scout", "at": hex(19, 8)}],
        "cities": cities
    })
}

fn opened(world: &Value, rules: &str) -> Session {
    let world: WorldDefinition = serde_json::from_value(world.clone()).unwrap();
    Session::new(world, rules).unwrap()
}

fn next_round(game: &mut Session) -> Settlement {
    end_turn(game);
    end_turn(game)
}

fn city(game: &Session, id: CityId) -> CityView {
    game.world().inspect_city(id).unwrap()
}

fn unhappy(game: &Session, id: CityId) -> BTreeMap<Cause, u32> {
    city(game, id).mood.unwrap().unhappy
}

fn score(game: &Session) -> u32 {
    game.world().observe().happiness.unwrap().score
}

fn remedies(game: &Session, id: CityId) -> BTreeMap<Cause, Vec<Remedy>> {
    let world = game.world();
    let seen = world.observe();
    seen.remedies(world.rulebook(), &city(game, id))
}

fn file(name: &str) -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("happiness-{name}.json"))
}

fn a_ratio_of(happy: u32) -> Session {
    let rules = tuned(json!({"happy_in_capital": happy, "rounds_between_censuses": 1000}));
    opened(&ten_isolated(), &rules)
}

fn ten_isolated() -> Value {
    let mut world = world(json!([
        {"owner": 1, "at": hex(2, 2), "population": 30},
        {"owner": 1, "at": hex(12, 2), "population": 30}
    ]));
    world["city_center"] =
        json!({"food": 70, "production": 20, "gold": 10, "science": 10, "culture": 10});
    world
}

#[test]
fn every_row_of_the_table_has_its_score_and_its_consequences() {
    let rows = [
        (25, 100, 0, 0),
        (12, 60, 0, 0),
        (10, 50, 0, 0),
        (7, 35, 30, 10),
        (3, 15, 70, 10),
    ];
    for (happy, score, slowdown, yield_loss) in rows {
        let mut game = a_ratio_of(happy);
        let seen = game.world().observe();
        let happiness = seen.happiness.unwrap();
        let counted = (happiness.happy, happiness.unhappy, happiness.score);
        assert_eq!(counted, (happy, 10, score));
        let discontent = Discontent {
            slowdown,
            yield_loss,
        };
        assert_eq!(seen.discontent(game.world().rulebook()), discontent);

        let queues = [(CAPITAL, "settler"), (SECOND, "workshop")];
        for (city, product) in queues {
            let order = json!({"set_production": {"city": city, "queue": [product]}});
            give(&mut game, &order).unwrap();
        }
        let grows_in = city(&game, SECOND).turns_to_grow();
        let forecast = game.world().preview_settlement();
        let settled = next_round(&mut game);
        assert_eq!(settled.happiness, forecast.happiness);
        assert_eq!(settled.cities, forecast.cities);
        let of_full = |full: i64, percent: u32| i128::from(full * i64::from(percent));
        let [capital, second] = &settled.cities[..] else {
            panic!("two cities")
        };
        let kept = 100 - yield_loss;
        assert_eq!(
            second.food_surplus.hundredths(),
            of_full(10, 100 - slowdown)
        );
        assert_eq!(second.food_stored, second.food_surplus);
        assert!(grows_in.is_some());
        let made = second.ledger.total;
        assert_eq!(made.food.hundredths(), of_full(70, 100));
        assert_eq!(made.gold.hundredths(), of_full(10, kept));
        assert_eq!(made.science.hundredths(), of_full(10, kept));
        assert_eq!(made.culture.hundredths(), of_full(10, kept));
        assert_eq!(second.production_added.hundredths(), of_full(20, kept));
        let trained = of_full(20, kept) * i128::from(100 - slowdown) / 100;
        assert_eq!(capital.production_added.hundredths(), trained);
        let lines = second.ledger.lines.iter();
        let blamed = lines.filter(|line| line.source == "unhappiness").count();
        assert_eq!(blamed, if yield_loss > 0 { 4 } else { 0 });
    }
}

#[test]
fn a_settler_takes_as_long_as_forecast_while_training_is_slow() {
    let mut game = a_ratio_of(3);
    let order = json!({"set_production": {"city": 1, "queue": ["settler"]}});
    give(&mut game, &order).unwrap();
    let book = game.world().rulebook().clone();
    let expected = book.turns_to_finish(&city(&game, CAPITAL), "settler");
    let mut turns = 0;
    loop {
        turns += 1;
        if next_round(&mut game).cities[0].completed.is_some() {
            break;
        }
    }
    assert_eq!(Some(turns), expected);
    let content = a_ratio_of(25);
    let quick = book.turns_to_finish(&city(&content, CAPITAL), "settler");
    assert!(quick < expected, "{quick:?} {expected:?}");
}

fn wanting(need: Cause) -> Session {
    let (_, building, _) = ANSWERS.into_iter().find(|answer| answer.0 == need).unwrap();
    let world = world(json!([
        {"owner": 1, "at": hex(2, 2), "population": 4},
        {"owner": 2, "at": hex(10, 2), "population": 4, "buildings": [building]},
        {"owner": 2, "at": hex(16, 2), "population": 4, "buildings": [building]}
    ]));
    let mut game = opened(&world, &rules_with(|_| {}));
    next_round(&mut game);
    game
}

#[test]
fn each_need_alone_leaves_the_citizens_it_does_not_reach() {
    for (need, building, _) in ANSWERS {
        let mut game = wanting(need);
        assert_eq!(unhappy(&game, CAPITAL), BTreeMap::from([(need, 2)]));
        assert_eq!(score(&game), 50);
        let remedies = remedies(&game, CAPITAL);
        assert_eq!(remedies[&need][0], Remedy::Build(building.into()));
        let seen = game.world().observe();
        let book = game.world().rulebook();
        let prospect = seen.preview_product(book, &seen.cities[0], building);
        assert_eq!(prospect.unwrap().with.mood.unwrap().unhappy(), 0);
        let census = seen.census.unwrap();
        assert_eq!(census.round, 2);
        assert_eq!(census.median.of(need).unwrap().hundredths(), 400);
        end_turn(&mut game);
        assert_eq!(game.world().observe().census, Some(census));
        assert_eq!(game.world().observe().happiness.unwrap().unhappy, 1);
    }
}

#[test]
fn a_building_eases_one_need_by_the_citizens_it_names() {
    let world = world(json!([
        {"owner": 1, "at": hex(2, 2), "population": 4, "buildings": ["court"]},
        {"owner": 2, "at": hex(10, 2), "population": 4, "buildings": ["bank", "school"]},
        {"owner": 2, "at": hex(16, 2), "population": 4, "buildings": ["bank", "school"]}
    ]));
    let rules = rules_with(|entries| {
        entries["court"] = json!({
            "source": {"building": {"cost": 20}},
            "effects": [
                {"kind": {"stat": {"ease": "poverty"}}, "amount": {"flat": 1}},
                {"kind": {"stat": "happiness"}, "amount": {"flat": 1}, "per": {"citizens": 4}}
            ]
        });
    });
    let mut game = opened(&world, &rules);
    next_round(&mut game);
    let mood = city(&game, CAPITAL).mood.unwrap();
    let expected = [(Cause::Poverty, 1), (Cause::Illiteracy, 2)];
    assert_eq!(mood.unhappy, expected.into());
    assert_eq!(mood.comforts["court"], 1);
    assert_eq!(mood.happy, 1, "the one citizen who is not unhappy");
}

#[test]
fn upkeep_makes_nobody_poor() {
    let gold = |upkeep: u32| {
        let rules = rules_with(|entries| {
            entries["arena"]["source"]["building"]["upkeep"] = json!(upkeep);
        });
        let world = world(json!([
            {"owner": 1, "at": hex(2, 2), "population": 4, "buildings": ["arena"]},
            {"owner": 2, "at": hex(10, 2), "population": 4},
            {"owner": 2, "at": hex(16, 2), "population": 4}
        ]));
        let mut game = opened(&world, &rules);
        next_round(&mut game);
        let made = city(&game, CAPITAL).output.gold.hundredths();
        (made, unhappy(&game, CAPITAL), game.world().observe().census)
    };
    let (free, costly) = (gold(0), gold(3));
    assert_eq!(free.0 - costly.0, 300);
    assert_eq!((free.1, free.2), (costly.1, costly.2));
}

#[test]
fn starvation_and_isolation_each_count_alone() {
    let mut hungry = world(json!([{"owner": 1, "at": hex(2, 2), "population": 4}]));
    hungry["city_center"]["food"] = json!(3);
    let game = opened(&hungry, &rules_with(|_| {}));
    assert_eq!(unhappy(&game, CAPITAL), [(Cause::Starvation, 3)].into());
    assert!(!remedies(&game, CAPITAL)[&Cause::Starvation].is_empty());

    let apart = world(json!([
        {"owner": 1, "at": hex(2, 2), "population": 4},
        {"owner": 1, "at": hex(12, 2), "population": 4}
    ]));
    let game = opened(&apart, &rules_with(|_| {}));
    assert_eq!(unhappy(&game, CAPITAL), BTreeMap::new());
    assert_eq!(unhappy(&game, SECOND), [(Cause::Isolation, 1)].into());
    assert_eq!(
        remedies(&game, SECOND)[&Cause::Isolation][0],
        Remedy::Connect
    );
}

#[test]
fn no_citizen_is_counted_twice() {
    let mut world = world(json!([
        {"owner": 1, "at": hex(2, 2), "population": 4},
        {"owner": 1, "at": hex(8, 2), "population": 6},
        {"owner": 2, "at": hex(14, 2), "population": 4,
         "buildings": ["granary", "bank", "school", "theater"]},
        {"owner": 2, "at": hex(18, 6), "population": 4,
         "buildings": ["granary", "bank", "school", "theater"]}
    ]));
    world["city_center"] = json!({"food": 9});
    let mut game = opened(&world, &tuned(json!({"percent_of_median": 200})));
    next_round(&mut game);
    let seen = game.world().observe();
    for city in &seen.cities {
        let mood = city.mood.as_ref().unwrap();
        assert!(mood.happy + mood.unhappy() <= city.population, "{mood:?}");
    }
    let crowded = &seen.cities[1];
    let mood = crowded.mood.as_ref().unwrap();
    assert_eq!(mood.unhappy(), crowded.population);
    let causes: Vec<_> = mood.unhappy.iter().map(|(&cause, &n)| (cause, n)).collect();
    let expected = [
        (Cause::Starvation, 1),
        (Cause::Isolation, 1),
        (Cause::Distress, 3),
    ];
    assert_eq!((crowded.population, &causes[..]), (5, &expected[..]));
}

fn luxuries_shared(road: bool) -> Session {
    let mut world = world(json!([
        {"owner": 1, "at": hex(2, 2), "population": 4},
        {"owner": 1, "at": hex(6, 2), "population": 6}
    ]));
    let mut tiles = vec![
        json!({"at": hex(2, 1), "terrain": "hill", "resource": "silver", "improvement": "mine"}),
    ];
    if road {
        tiles.extend((3..6).map(|column| json!({"at": hex(column, 2), "road": "complete"})));
    }
    world["map"]["tiles"] = json!(tiles);
    world["city_center"]["food"] = json!(20);
    opened(&world, &tuned(json!({"happy_in_capital": 0})))
}

fn worked_example(road: bool, weigh_house: bool) -> (u32, u32, u32) {
    let rules = rules_with(|entries| {
        let shipped: Value = serde_json::from_str(SHIPPED).unwrap();
        entries["unhappiness"] = shipped["entries"]["unhappiness"].clone();
        entries["unhappiness"]["source"]["happiness"]["rounds_between_censuses"] = json!(2);
        entries["mint"] = json!({
            "source": {"building": {"cost": 20}},
            "effects": [{"kind": {"yield": "gold"}, "amount": {"flat": 10}}]
        });
        entries["scales"] = json!({
            "source": {"building": {"cost": 20}},
            "effects": shipped["entries"]["weigh_house"]["effects"]
        });
    });
    let second: &[&str] = if weigh_house { &["scales"] } else { &[] };
    let mut world = world(json!([
        {"owner": 1, "at": hex(2, 2), "population": 8},
        {"owner": 1, "at": hex(6, 2), "population": 7, "buildings": second},
        {"owner": 2, "at": hex(10, 2), "population": 7, "buildings": ["mint"]},
        {"owner": 2, "at": hex(14, 2), "population": 7, "buildings": ["mint"]},
        {"owner": 2, "at": hex(18, 2), "population": 7, "buildings": ["mint"]}
    ]));
    world["city_center"]["food"] = json!(20);
    if road {
        let hexes = (2..=6).map(|column| json!({"at": hex(column, 2), "road": "complete"}));
        world["map"]["tiles"] = hexes.collect();
    }
    let mut game = opened(&world, &rules);
    next_round(&mut game);
    let happiness = game.world().observe().happiness.unwrap();
    (happiness.happy, happiness.unhappy, happiness.score)
}

#[test]
fn the_worked_example_in_the_rules_holds() {
    assert_eq!(worked_example(false, false), (3, 9, 16));
    assert_eq!(worked_example(true, false), (3, 5, 30));
    assert_eq!(worked_example(true, true), (3, 4, 37));
}

#[test]
fn a_luxury_pleases_a_citizen_in_every_city_the_pool_reaches() {
    let joined = luxuries_shared(true);
    let comforts = |game: &Session, id| city(game, id).mood.unwrap().comforts;
    let silver = BTreeMap::from([("silver".to_owned(), 1)]);
    assert_eq!(comforts(&joined, CAPITAL), silver);
    assert_eq!(comforts(&joined, SECOND), silver);
    assert_eq!(score(&joined), 100);
    let apart = luxuries_shared(false);
    assert_eq!(comforts(&apart, CAPITAL), silver);
    assert_eq!(comforts(&apart, SECOND), BTreeMap::new());
    let happiness = apart.world().observe().happiness.unwrap();
    assert_eq!(
        (happiness.happy, happiness.unhappy, happiness.score),
        (1, 2, 25)
    );
}

#[test]
fn the_closed_pass_moves_the_score_only_while_it_is_closed() {
    let world = fixture()["world"].clone();
    let rules = without_needs();
    let mut game = opened(&world, &rules);
    let mut control = opened(&world, &rules);
    let mut plan = BTreeMap::from([(2, withdraw()), (5, grant())]);
    let mut scores = Vec::new();
    for round in 1..=8 {
        end_turn(&mut game);
        end_turn(&mut control);
        if let Some(order) = plan.remove(&round) {
            give(&mut game, &order).unwrap();
        }
        let settled = end_turn(&mut game);
        let usual = end_turn(&mut control);
        let is_closed = (2..5).contains(&round);
        let isolated = |settled: &Settlement| {
            let mood = settled.cities[1].mood.clone().unwrap();
            mood.unhappy.get(&Cause::Isolation).copied()
        };
        assert_eq!(isolated(&settled), is_closed.then_some(2), "round {round}");
        assert_eq!(isolated(&usual), None);
        let [score, usual] = [settled, usual].map(|it| it.happiness.unwrap().score);
        assert_eq!(score != usual, is_closed, "round {round}: {score} {usual}");
        scores.push(score);
    }
    assert_eq!(scores[0], scores[7]);
    assert!(scores[2] < scores[0]);

    let mut game = opened(&world, &rules);
    end_turn(&mut game);
    let seen = |game: &Session| game.world().observe();
    let before = seen(&game).happiness;
    give(&mut game, &withdraw()).unwrap();
    assert_eq!(seen(&game).happiness, before, "the rival's own score");
}

#[test]
fn a_link_preview_shows_the_mood_that_follows() {
    let mut game = opened(&fixture()["world"], &rules_with(|_| {}));
    let preview = common::closed_pass::preview(
        &game,
        common::closed_pass::PASS,
        sim::LinkChange::Passage(false),
    );
    let preview = preview.unwrap();
    end_turn(&mut game);
    give(&mut game, &withdraw()).unwrap();
    let settled = end_turn(&mut game);
    assert_eq!(preview[0].city, B);
    assert_eq!(preview[0].mood, settled.cities[1].mood);
}

#[test]
fn every_seat_reads_the_same_census_and_city_states_stay_out_of_it() {
    let mut world = world(json!([
        {"owner": 1, "at": hex(2, 2), "population": 4},
        {"owner": 2, "at": hex(10, 2), "population": 5, "buildings": ["bank"]},
        {"owner": 3, "at": hex(16, 6), "population": 3, "buildings": ["bank", "school"]}
    ]));
    let rules = tuned(json!({"rounds_between_censuses": 3}));
    let mut without_it = world.clone();
    without_it["cities"].as_array_mut().unwrap().pop();
    let mut without_it = opened(&without_it, &rules);
    next_round(&mut without_it);
    next_round(&mut without_it);
    let expected = without_it.world().observe().census;
    world["city_states"] = json!([{"actor": 3, "identity": "venice", "computer": false}]);
    let mut game = opened(&world, &rules);
    let mut published = BTreeMap::new();
    for _ in 0..24 {
        let seen = game.world().observe();
        let round = seen.round;
        assert_eq!(
            seen.census.map(|it| it.round),
            (round >= 3).then(|| round - round % 3)
        );
        assert_eq!(*published.entry(round).or_insert(seen.census), seen.census);
        if round == 3 {
            assert_eq!(seen.census, expected);
        }
        let is_city_state = seen.map.actor == ActorId(3);
        assert_eq!(seen.happiness.is_none(), is_city_state);
        assert_eq!(seen.cities[0].mood.is_none(), is_city_state);
        end_turn(&mut game);
    }
}

#[test]
fn a_road_changes_nothing_that_the_world_expects() {
    let census = |road: bool| {
        let game = luxuries_shared(road);
        let mut game = game;
        next_round(&mut game);
        let gold = city(&game, SECOND).output.gold;
        (game.world().observe().census, gold)
    };
    let (apart, joined) = (census(false), census(true));
    assert!(joined.1 > apart.1);
    assert_eq!(joined.0, apart.0);
}

#[test]
fn founding_the_missing_link_is_previewed_with_the_score_it_brings() {
    let mut world = world(json!([
        {"owner": 1, "at": hex(2, 2), "population": 4},
        {"owner": 1, "at": hex(10, 2), "population": 12}
    ]));
    let site = hex(6, 2);
    let paved = (3..10).filter(|&column| column != site.column);
    let mut tiles: Vec<_> = paved
        .map(|column| json!({"at": hex(column, 2), "road": "complete"}))
        .collect();
    tiles.push(json!({
        "at": site, "terrain": "hill", "resource": "silver"
    }));
    world["map"]["tiles"] = json!(tiles);
    world["city_center"]["food"] = json!(30);
    world["settler"]["at"] = json!(site);
    let mut game = opened(&world, &without_needs());
    let before = score(&game);
    let seen = game.world().observe();
    let preview = seen.preview_founding(game.world().rulebook(), site, &[]);
    let preview = preview.unwrap();
    give(&mut game, &json!({"found_city": {"settler": 1}})).unwrap();
    assert!(before < 50 && score(&game) > before);
    let founded = city(&game, preview.city);
    assert_eq!(founded.discontent, preview.discontent);
    assert_eq!(founded.food_surplus, preview.food_surplus);
    assert_eq!(founded.output, preview.output);
    assert_eq!(founded.mood, preview.mood);
}

#[test]
fn a_census_survives_saving_and_a_forged_one_is_refused() {
    let rules = rules_with(|_| {});
    let path = file("census");
    let before_any = opened(&world(json!([])), &rules);
    before_any.save(&path).unwrap();
    assert!(Session::load(&path, &rules).is_ok());
    let mut game = wanting(Cause::Poverty);
    game.save(&path).unwrap();
    let mut resumed = Session::load(&path, &rules).unwrap();
    for _ in 0..4 {
        assert_eq!(next_round(&mut resumed), next_round(&mut game));
        assert_eq!(resumed.world().observe(), game.world().observe());
    }
    let saved: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let forge = |change: fn(&mut Value)| {
        let mut data = saved.clone();
        change(&mut data["payload"]["position"]);
        data["checksum"] = json!(sim::fingerprint(&data["payload"]));
        std::fs::write(&path, data.to_string()).unwrap();
        Session::load(&path, &rules).err()
    };
    let refused = Some("invalid saved census".to_owned());
    let missing = |position: &mut Value| {
        position.as_object_mut().unwrap().remove("census");
    };
    assert_eq!(forge(missing), refused);
    assert_eq!(forge(|it| it["census"]["round"] = json!(1)), refused);
    assert_eq!(
        forge(|it| it["census"]["median"]["gold"] = json!(-1)),
        refused
    );
    assert_eq!(
        forge(|it| it["census"]["median"]["gold"] = json!(10_000_000_000_000_u64)),
        refused
    );
    assert_eq!(forge(|_| {}), None);
}

#[test]
fn the_log_says_when_unhappiness_begins_to_cost_something_and_when_it_ends() {
    let mut game = opened(&fixture()["world"], &without_needs());
    let mut plan = BTreeMap::from([(2, withdraw()), (4, grant())]);
    for round in 1..=6 {
        end_turn(&mut game);
        if let Some(order) = plan.remove(&round) {
            give(&mut game, &order).unwrap();
        }
        end_turn(&mut game);
    }
    let moods = game.notices().iter();
    let moods = moods.filter_map(|notice| match notice.kind {
        News::Mood(score) => Some((notice.round, score < BALANCED_SCORE)),
        _ => None,
    });
    assert_eq!(moods.collect::<Vec<_>>(), [(3, true), (5, false)]);
}

#[test]
fn malformed_happiness_names_the_entry_and_the_field() {
    let building = |effect: Value| {
        rules_with(|entries| {
            entries["court"] = json!({"source": {"building": {"cost": 1}}, "effects": [effect]});
        })
    };
    let ease = json!({"stat": {"ease": "poverty"}});
    let cases = [
        (
            tuned(json!({"yield_loss": 100})),
            "entries.unhappiness.source.happiness.yield_loss",
        ),
        (
            tuned(json!({"most_slowdown": 100})),
            "source.happiness.most_slowdown",
        ),
        (
            tuned(json!({"rounds_between_censuses": 0})),
            "rounds_between_censuses",
        ),
        (
            rules_with(|e| e["again"] = e["unhappiness"].clone()),
            "sets the rules already",
        ),
        (
            rules_with(|e| {
                e["unhappiness"]["effects"] =
                    json!([{"kind": {"yield": "gold"}, "amount": {"flat": 1}}]);
            }),
            "entries.unhappiness.effects",
        ),
        (
            building(json!({"kind": ease, "amount": {"percent": 5}})),
            "entries.court.effects[0]",
        ),
        (
            building(json!({"kind": ease, "amount": {"flat": 0}})),
            "whole citizens",
        ),
        (
            building(json!({"kind": ease, "amount": {"flat": 1},
                "per": {"worked_improvement": "mine"}})),
            "worked improvements",
        ),
        (
            building(json!({"kind": {"stat": {"ease": "envy"}}, "amount": {"flat": 1}})),
            "envy",
        ),
        (
            rules_with(|e| {
                e["silver"]["effects"] = json!([{"kind": ease, "amount": {"flat": 1}}]);
            }),
            "entries.silver.effects[0]",
        ),
        (
            rules_with(|e| {
                e["workshop"]["effects"] = json!([{"kind": ease, "amount": {"flat": 1}}]);
                e.as_object_mut().unwrap().remove("unhappiness");
            }),
            "no happiness to change",
        ),
    ];
    for (rules, expected) in cases {
        let problem = Content::load(&rules).unwrap_err();
        assert!(problem.contains(expected), "{expected:?} in {problem:?}");
    }
}

fn planned_order(game: &Session, memory: &mut Memory) -> Order {
    let world = game.world();
    Turn::new(memory)
        .next(&world.observe(), world.rulebook())
        .order
}

fn first_choice(happy: u32) -> String {
    let mut game = a_ratio_of(happy);
    let mut memory = Memory::default();
    loop {
        let order = planned_order(&game, &mut memory);
        if let Order::SetProduction { queue, .. } = &order {
            return queue[0].clone();
        }
        assert_ne!(order, Order::EndTurn);
        game.play(HUMAN, &order).unwrap();
    }
}

#[test]
fn a_rival_below_balance_builds_what_contents_its_citizens() {
    assert_eq!(first_choice(3), "arena");
    assert_eq!(first_choice(7), "arena");
    assert_ne!(first_choice(25), "arena");
}

fn work_after_a_turn(game: &mut Session) -> String {
    let mut memory = Memory::default();
    let mut turn = Turn::new(&mut memory);
    loop {
        let world = game.world();
        let order = turn.next(&world.observe(), world.rulebook()).order;
        if order == Order::EndTurn {
            return city(game, CAPITAL).queue[0].clone();
        }
        game.play(HUMAN, &order).unwrap();
    }
}

#[test]
fn a_rival_drops_a_settler_for_something_better_only_while_training_is_slow() {
    let mut world = ten_isolated();
    let scouts = [(7, 6), (13, 6), (17, 2)].into_iter().zip(10..);
    let scouts = scouts.map(|((column, row), id)| {
        json!({"owner": 1, "id": id, "kind": "scout", "at": hex(column, row)})
    });
    world["units"] = scouts.collect();
    let work_at = |happy| {
        let rules = tuned(json!({"happy_in_capital": happy, "rounds_between_censuses": 1000}));
        let mut game = opened(&world, &rules);
        let order = json!({"set_production": {"city": 1, "queue": ["settler"]}});
        give(&mut game, &order).unwrap();
        work_after_a_turn(&mut game)
    };
    assert_eq!(work_at(3), "arena");
    assert_eq!(work_at(25), "settler");
}

#[test]
fn a_rival_founds_with_a_settler_it_has_even_if_happiness_suffers() {
    let rich = ANSWERS.map(|(_, building, _)| building);
    let mut world = world(json!([
        {"owner": 1, "at": hex(2, 2), "population": 20, "buildings": rich},
        {"owner": 2, "at": hex(12, 2), "population": 20, "buildings": rich}
    ]));
    world["city_center"] = json!({"food": 12, "production": 3});
    world["settler"]["at"] = json!(hex(6, 5));
    let rules = rules_with(|entries| {
        entries["unhappiness"]["source"]["happiness"]["percent_per_city"] = json!(100);
        for building in rich {
            entries[building]["effects"][0]["amount"]["flat"] = json!(60);
        }
    });
    let mut game = opened(&world, &rules);
    next_round(&mut game);
    let mut memory = Memory::default();
    for _ in 0..12 {
        let order = planned_order(&game, &mut memory);
        if matches!(order, Order::FoundCity { .. }) {
            let before = score(&game);
            game.play(HUMAN, &order).unwrap();
            assert!(score(&game) < before);
            return;
        }
        game.play(HUMAN, &order).unwrap();
        if order == Order::EndTurn {
            end_turn(&mut game);
        }
    }
    panic!("the settler waits");
}

#[test]
fn a_low_score_does_not_make_a_rival_careless_about_upkeep() {
    let rules = rules_with(|entries| {
        let rates = &mut entries["unhappiness"]["source"]["happiness"];
        rates["smallest_city"] = json!(100);
        rates["happy_in_capital"] = json!(0);
        entries["wages"] = json!({
            "source": {"upkeep": {"free_units": 0, "gold_per_unit": 200, "road_hexes_per_gold": 2}},
            "effects": []
        });
        for (_, entry) in entries.as_object_mut().unwrap() {
            let yields_gold = entry["effects"].to_string().contains("gold");
            if let Some(building) = entry["source"].get_mut("building")
                && !yields_gold
            {
                building["upkeep"] = json!(1);
            }
        }
    });
    let mut world = ten_isolated();
    world["city_center"] = json!({"food": 70, "production": 8, "gold": 40});
    world["units"] = json!([{"owner": 1, "id": 10, "kind": "scout", "at": hex(7, 6)}]);
    let mut game = opened(&world, &rules);
    for id in [1, 2] {
        let order = json!({"set_production": {"city": id, "queue": ["day_labor"]}});
        give(&mut game, &order).unwrap();
    }
    assert!(score(&game) <= 35);
    let work = work_after_a_turn(&mut game);
    let upkeep = game.world().rulebook().building_upkeep(&work);
    assert_eq!(upkeep.hundredths(), 0, "{work}");
}

#[test]
fn a_settler_chosen_while_training_is_slow_stays_the_choice() {
    let mut chosen = 0;
    for seed in 5..=8 {
        let mut game = Session::new(frontier(seed), SHIPPED).unwrap();
        let mut memory = Memory::default();
        while game.world().round() <= 70 {
            let order = planned_order(&game, &mut memory);
            game.play(HUMAN, &order).unwrap();
            let Order::SetProduction { city: at, queue } = &order else {
                continue;
            };
            if queue[0] != "settler" || city(&game, *at).discontent.slowdown == 0 {
                continue;
            }
            chosen += 1;
            let again = planned_order(&game, &mut memory.clone());
            let changes_its_mind =
                matches!(&again, Order::SetProduction { city, .. } if city == at);
            assert!(!changes_its_mind, "seed {seed}: {again:?}");
        }
    }
    assert!(chosen > 0);
}

#[test]
fn every_unhappy_citizen_has_a_cause_and_a_remedy_that_works() {
    let (mut works, mut builds) = (0, 0);
    for seed in 1..=5 {
        let mut game = Session::new(frontier(seed), SHIPPED).unwrap();
        let mut memory = Memory::default();
        while game.world().round() <= 60 {
            let round = game.world().round();
            let mut turn = Turn::new(&mut memory);
            while game.world().round() == round {
                let order = turn
                    .next(&game.world().observe(), game.world().rulebook())
                    .order;
                game.play(HUMAN, &order).unwrap();
            }
            let world = game.world();
            let (seen, book) = (world.observe(), world.rulebook());
            let mut total = 0;
            for city in &seen.cities {
                let mood = city.mood.as_ref().unwrap();
                total += mood.unhappy();
                assert!(mood.happy + mood.unhappy() <= city.population);
                let remedies = seen.remedies(book, city);
                assert!(remedies.keys().eq(mood.unhappy.keys()));
                for (cause, remedies) in &remedies {
                    assert!(!remedies.is_empty(), "{cause:?}");
                    for remedy in remedies {
                        let after = match remedy {
                            Remedy::Work(at) => {
                                works += 1;
                                seen.preview_lock(book, city, *at).unwrap()
                            }
                            Remedy::Build(id) => {
                                builds += 1;
                                seen.preview_product(book, city, id).unwrap().with
                            }
                            _ => continue,
                        };
                        let after = after.mood.unwrap();
                        assert!(after.unhappy() < mood.unhappy());
                        let left = after.unhappy.get(cause).copied().unwrap_or_default();
                        assert!(left < mood.unhappy[cause], "{remedy:?} for {cause:?}");
                    }
                }
            }
            assert_eq!(seen.happiness.unwrap().unhappy, total);
        }
    }
    assert!(works > 10 && builds > 50, "{works} {builds}");
}

#[test]
fn a_preview_is_the_city_that_follows_whatever_the_score() {
    let mut low = 0;
    for seed in 5..=8 {
        let mut game = Session::new(frontier(seed), SHIPPED).unwrap();
        let mut memory = Memory::default();
        while game.world().round() <= 70 {
            let order = planned_order(&game, &mut memory);
            let world = game.world();
            let (seen, book) = (world.observe(), world.rulebook());
            low += u32::from(seen.discontent(book).yield_loss > 0);
            let forecast = match &order {
                Order::FoundCity { settler } => {
                    let units = seen.map.units.iter();
                    let at = units.clone().find(|unit| unit.id == *settler).unwrap().at;
                    Some(seen.preview_founding(book, at, &[]).unwrap())
                }
                _ => None,
            };
            game.play(HUMAN, &order).unwrap();
            if let Some(expected) = forecast {
                let founded = city(&game, expected.city);
                assert_eq!(founded.output, expected.output);
                assert_eq!(founded.mood, expected.mood);
                assert_eq!(founded.discontent, expected.discontent);
            }
            if order != Order::EndTurn {
                continue;
            }
            let world = game.world();
            let (seen, book) = (world.observe(), world.rulebook());
            for city in &seen.cities {
                let own = city
                    .territory
                    .iter()
                    .find(|at| **at != city.at && !city.worked_tiles.contains(at));
                let Some(&at) = own.filter(|_| seen.round % 7 == 0) else {
                    continue;
                };
                let expected = seen.preview_lock(book, city, at).unwrap();
                let mut after = game.world().clone();
                let tile = at;
                let lock = Order::LockCitizen {
                    city: city.city,
                    tile,
                };
                after.apply(&lock).unwrap();
                assert_eq!(after.inspect_city(city.city).unwrap(), expected);
            }
        }
    }
    assert!(low > 0, "no empire was ever unhappy enough");
}
