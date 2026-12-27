#[allow(dead_code)]
mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::thread;

use common::closed_pass::{A, B, edited_under, end_turn, fixture, give, grant, tile_of, withdraw};
use common::frontier::play_human;
use common::{RULES, SHIPPED};
use rivals::{Choice, Decision, Goal, Memory, Turn, best_known_site, sites_worth_settling};
use serde_json::{Value, json};
use session::{News, Session};
use sim::{
    ActorId, CityId, CityView, Content, Hex, Order, Resource, Settlement, UnitKind, WorldDefinition,
};

const LENGTH: usize = 10;

fn hex(column: u16, row: u16) -> Hex {
    Hex { column, row }
}

fn rules_with(edit: impl FnOnce(&mut Value)) -> String {
    let mut rules: Value = serde_json::from_str(RULES).unwrap();
    let shipped: Value = serde_json::from_str(SHIPPED).unwrap();
    let entries = &mut rules["entries"];
    for id in ["venice", "jade", "amber"] {
        entries[id] = shipped["entries"][id].clone();
    }
    entries["unhappiness"] = json!({
        "source": {"happiness": {
            "rounds_between_censuses": 1000, "smallest_city": 100,
            "percent_of_median": 100, "percent_per_city": 0,
            "happy_in_capital": 3, "happy_per_luxury": 0,
            "slowdown_per_point": 2, "most_slowdown": 80, "yield_loss": 10
        }},
        "effects": []
    });
    entries["golden_age"]["source"]["golden_age"]["cost"] =
        json!({"first": 3, "more_each_time": 20, "percent_per_city": 0});
    entries["festival"] = json!({
        "source": {"celebration": {"rounds": 10, "smallest_city": 5, "patience": 30}},
        "effects": [{"kind": {"stat": "growth"}, "amount": {"percent": 25}}]
    });
    edit(entries);
    rules.to_string()
}

fn with_cost(first: u32, more_each_time: u32, percent_per_city: u32) -> String {
    rules_with(|entries| {
        entries["golden_age"]["source"]["golden_age"]["cost"] = json!({
            "first": first, "more_each_time": more_each_time,
            "percent_per_city": percent_per_city
        });
    })
}

fn without_ages() -> String {
    with_cost(60_000, 0, 0)
}

fn world(cities: Value, tiles: Value) -> Value {
    json!({
        "map": {"columns": 24, "rows": 9, "tiles": tiles},
        "city_center": {"food": 60, "production": 10, "gold": 10},
        "buildings": [],
        "settler": {"id": 1, "at": hex(0, 8)},
        "rivals": [{"actor": 2, "computer": false}],
        "units": [{"owner": 2, "id": 1, "kind": "scout", "at": hex(23, 8)}],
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

fn file(name: &str) -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("celebration-{name}.json"))
}

fn luxury(id: &str) -> Resource {
    serde_json::from_value(json!(id)).unwrap()
}

fn wish(game: &Session, id: CityId) -> Option<String> {
    let wish = city(game, id).wish?;
    Some(wish.luxury.id().to_owned())
}

fn celebrated(game: &Session, id: CityId) -> bool {
    city(game, id).celebration.is_some()
}

fn one_city(size: u32) -> Value {
    let cities = json!([{"owner": 1, "at": hex(2, 2), "population": size}]);
    world(cities, json!([]))
}

fn golden_settlements(game: &mut Session, count: usize) -> Vec<usize> {
    let mut golden = Vec::new();
    for number in 1..=count {
        let shown = city(game, A).output;
        let forecast = game.world().preview_settlement();
        let settled = next_round(game);
        assert_eq!(settled.golden_age, forecast.golden_age);
        assert_eq!(settled.cities, forecast.cities);
        let made = &settled.cities[0].ledger;
        assert_eq!(made.total, shown, "settlement {number}");
        let extra = made.lines.iter().any(|line| line.source == "golden_age");
        let production = made.total.production.hundredths();
        assert_eq!(production, if extra { 1200 } else { 1000 });
        golden.extend(extra.then_some(number));
    }
    golden
}

#[test]
fn an_age_raises_the_next_ten_settlements_and_pays_in_its_last_one() {
    let mut game = opened(&one_city(4), &with_cost(9, 1000, 0));
    let golden = golden_settlements(&mut game, 16);
    assert_eq!(golden, (4..4 + LENGTH).collect::<Vec<_>>());
    let news = game.notices().iter();
    let news = news.filter_map(|notice| match notice.kind {
        News::GoldenAge { turns } => Some((notice.round, turns)),
        News::GoldenAgeEnded => Some((notice.round, 0)),
        _ => None,
    });
    assert_eq!(news.collect::<Vec<_>>(), [(4, 10), (14, 0)]);
}

#[test]
fn an_age_that_begins_early_follows_on_and_neither_loses_a_turn() {
    let mut game = opened(&one_city(4), &with_cost(3, 20, 0));
    let mut begun = Vec::new();
    let mut control = opened(&one_city(4), &with_cost(3, 20, 0));
    for number in 1..=22 {
        let age = next_round(&mut control).golden_age.unwrap();
        if age.began {
            begun.push((number, age.turns_left));
        }
    }
    assert_eq!(begun, [(1, 10), (9, 12)]);
    let golden = golden_settlements(&mut game, 23);
    assert_eq!(golden, (2..2 + 2 * LENGTH).collect::<Vec<_>>());
}

#[test]
fn an_age_from_the_setup_is_followed_by_one_the_meter_brings() {
    let mut world = one_city(4);
    world["sources"] = json!(["golden_age"]);
    let mut game = opened(&world, &with_cost(9, 1000, 0));
    assert_eq!(
        golden_settlements(&mut game, 22),
        (1..20).collect::<Vec<_>>()
    );
}

#[test]
fn the_meter_counts_the_whole_empire_and_every_city_raises_the_cost() {
    let cities = json!([
        {"owner": 1, "at": hex(2, 2), "population": 4},
        {"owner": 1, "at": hex(8, 2), "population": 4},
        {"owner": 1, "at": hex(14, 2), "population": 4}
    ]);
    let rules = rules_with(|entries| {
        let rates = &mut entries["unhappiness"]["source"]["happiness"];
        rates["happy_in_capital"] = json!(16);
        entries["golden_age"]["source"]["golden_age"]["cost"] =
            json!({"first": 20, "more_each_time": 15, "percent_per_city": 5});
    });
    let mut game = opened(&world(cities, json!([])), &rules);
    let seen = game.world().observe();
    let happiness = seen.happiness.unwrap();
    assert!(happiness.unhappy > 0 && happiness.happy > happiness.unhappy);
    let each_turn = happiness.happy - happiness.unhappy;
    let meter = seen.golden_age.unwrap();
    assert_eq!(
        (meter.points, meter.cost, meter.each_turn, meter.turns_left),
        (0, 22, each_turn, 0)
    );
    let mut points = 0;
    loop {
        let before = game.world().observe().golden_age.unwrap();
        let age = next_round(&mut game).golden_age.unwrap();
        points += before.each_turn;
        assert_eq!(age.added, before.each_turn);
        assert_eq!(age.began, before.turns_to_next() == Some(1));
        if age.began {
            break;
        }
        assert_eq!(age.points, points);
    }
    let meter = game.world().observe().golden_age.unwrap();
    assert_eq!((meter.points, meter.cost), (points - 22, 38));
    assert_eq!(meter.turns_left, 10);
}

#[test]
fn below_balance_the_meter_stands_still() {
    let cities = json!([
        {"owner": 1, "at": hex(2, 2), "population": 4},
        {"owner": 1, "at": hex(12, 2), "population": 30}
    ]);
    let mut game = opened(&world(cities, json!([])), &with_cost(9, 0, 0));
    for _ in 0..3 {
        let age = next_round(&mut game).golden_age.unwrap();
        assert_eq!((age.added, age.points, age.began), (0, 0, false));
    }
    let meter = game.world().observe().golden_age.unwrap();
    assert_eq!(meter.turns_to_next(), None);
}

fn silver_pass(open: bool) -> Value {
    let mut world = fixture()["world"].clone();
    for at in [hex(1, 1), hex(2, 1)] {
        tile_of(&mut world, at)["resource"] = json!("silver");
    }
    if !open {
        world["passage_rights"] = json!([]);
    }
    world
}

#[test]
fn a_city_celebrates_when_the_pass_opens_and_reopening_it_never_pays_twice() {
    let mut game = opened(&silver_pass(false), &without_ages());
    let mut plan = BTreeMap::from([
        (6, grant()),
        (9, withdraw()),
        (12, grant()),
        (30, withdraw()),
        (33, grant()),
    ]);
    let mut begun = Vec::new();
    let mut faster = Vec::new();
    for number in 1..=45 {
        end_turn(&mut game);
        if let Some(order) = plan.remove(&number) {
            give(&mut game, &order).unwrap();
        }
        let settled = end_turn(&mut game);
        let report = settled.cities.iter().find(|it| it.city == B).unwrap();
        begun.extend(report.celebrates.map(|it| (number, it.id().to_owned())));
        faster.extend(celebrated(&game, B).then_some(number));
        assert_eq!(settled.cities[0].celebrates, None);
        if number < 6 {
            assert_eq!(wish(&game, B).as_deref(), Some("silver"));
        } else {
            assert_eq!(wish(&game, B), None);
        }
    }
    assert_eq!(begun, [(6, "silver".to_owned())]);
    assert_eq!(faster, (6..6 + LENGTH as i32).collect::<Vec<_>>());
    let news = game.notices().iter();
    let news = news.filter_map(|notice| match notice.kind {
        News::AsksFor { city, .. } => Some((notice.round, city, "asks")),
        News::Celebrates { city, .. } => Some((notice.round, city, "celebrates")),
        _ => None,
    });
    assert_eq!(
        news.collect::<Vec<_>>(),
        [(2, B, "asks"), (7, B, "celebrates")]
    );
}

#[test]
fn an_isolated_city_does_not_celebrate_what_the_rest_of_the_empire_has() {
    let mut game = opened(&silver_pass(false), &without_ages());
    for _ in 0..40 {
        let settled = next_round(&mut game);
        let silver = settled.cities[0].resources[&luxury("silver")];
        assert!(silver.supply > 0);
        assert_eq!(settled.cities[1].celebrates, None);
        assert_eq!(wish(&game, B).as_deref(), Some("silver"));
    }
}

#[test]
fn a_luxury_that_arrives_unasked_is_never_asked_for_later() {
    let mut game = opened(&silver_pass(true), &without_ages());
    let mut plan = BTreeMap::from([(3, withdraw()), (8, grant())]);
    for round in 1..=12 {
        end_turn(&mut game);
        if let Some(order) = plan.remove(&round) {
            give(&mut game, &order).unwrap();
        }
        let settled = end_turn(&mut game);
        assert_eq!(settled.cities[1].celebrates, None);
        assert_eq!(wish(&game, B), None);
    }
}

fn fast_growing(happy: u32) -> (Session, i128) {
    let cities = json!([
        {"owner": 1, "at": hex(2, 2), "population": 30},
        {"owner": 1, "at": hex(8, 2), "population": 10},
        {"owner": 1, "at": hex(16, 2), "population": 30}
    ]);
    let mut tiles = vec![
        json!({"at": hex(2, 1), "terrain": "hill", "resource": "silver", "improvement": "mine"}),
    ];
    tiles.extend((3..8).map(|column| json!({"at": hex(column, 2), "road": "complete"})));
    let rules = rules_with(|entries| {
        let rates = &mut entries["unhappiness"]["source"]["happiness"];
        rates["happy_in_capital"] = json!(happy);
        entries["golden_age"]["source"]["golden_age"]["cost"]["first"] = json!(60_000);
    });
    let mut game = opened(&world(cities, json!(tiles)), &rules);
    game = edited_under(&rules, &game, |position| {
        position["actors"][0]["empire"]["cities"][1]["festivity"] =
            json!({"wish": {"luxury": "silver", "until": 20}});
    })
    .unwrap();
    next_round(&mut game);
    let view = city(&game, B);
    assert_eq!(view.percent_faster, 25);
    let eaten = 200 * i128::from(view.population);
    (game, view.output.food.hundredths() - eaten)
}

#[test]
fn a_celebration_and_unhappiness_are_added_before_they_change_growth() {
    for happy in [40, 4] {
        let (mut game, full) = fast_growing(happy);
        let view = city(&game, B);
        let slowdown = i128::from(view.discontent.slowdown);
        assert_eq!(slowdown > 0, happy == 4);
        let expected = full * (125 - slowdown) / 100;
        assert_eq!(view.food_surplus.hundredths(), expected);
        let settled = next_round(&mut game);
        assert_eq!(settled.cities[1].food_surplus.hundredths(), expected);
    }
}

fn far_apart(tiles: Value) -> Value {
    let cities = json!([
        {"owner": 1, "at": hex(2, 2), "population": 5},
        {"owner": 1, "at": hex(11, 2), "population": 5},
        {"owner": 1, "at": hex(20, 2), "population": 4},
        {"owner": 2, "at": hex(2, 7), "population": 5}
    ]);
    let mut world = world(cities, tiles);
    world["city_center"]["food"] = json!(10);
    world
}

fn deposit(at: Hex, resource: &str) -> Value {
    json!({"at": at, "terrain": "hill", "resource": resource})
}

#[test]
fn each_city_asks_for_the_nearest_luxury_nobody_else_asks_for() {
    let tiles = json!([deposit(hex(7, 2), "silver"), deposit(hex(15, 2), "jade")]);
    let mut world = far_apart(tiles);
    world["units"] = json!([
        {"owner": 1, "id": 2, "kind": "scout", "at": hex(7, 4)},
        {"owner": 1, "id": 3, "kind": "scout", "at": hex(15, 4)},
        {"owner": 2, "id": 1, "kind": "scout", "at": hex(23, 8)}
    ]);
    let mut game = opened(&world, &without_ages());
    let settled = next_round(&mut game);
    let asked = settled.cities.iter().map(|it| it.asks_for);
    let asked: Vec<_> = asked.map(|it| it.map(|it| it.id())).collect();
    assert_eq!(asked, [Some("silver"), Some("jade"), None]);
}

#[test]
fn a_city_asks_for_nothing_unseen_foreign_or_on_its_own_doorstep() {
    let far = hex(20, 6);
    let doorstep = hex(5, 2);
    let abroad = hex(3, 7);
    let cases = [
        (deposit(far, "silver"), false),
        (deposit(doorstep, "silver"), false),
        (deposit(abroad, "silver"), false),
        (deposit(hex(7, 5), "silver"), true),
    ];
    for (tile, asks) in cases {
        let mut world = far_apart(json!([tile]));
        world["cities"].as_array_mut().unwrap().remove(1);
        world["units"] = json!([
            {"owner": 1, "id": 2, "kind": "scout", "at": hex(6, 4)},
            {"owner": 1, "id": 3, "kind": "scout", "at": hex(4, 5)},
            {"owner": 2, "id": 1, "kind": "scout", "at": hex(23, 8)}
        ]);
        let mut game = opened(&world, &without_ages());
        let at: Hex = serde_json::from_value(tile["at"].clone()).unwrap();
        assert_eq!(game.world().map().tiles.contains_key(&at), at != far);
        next_round(&mut game);
        assert_eq!(wish(&game, A).is_some(), asks, "{tile}");
    }
}

#[test]
fn a_luxury_on_foreign_land_next_door_is_no_novelty_either() {
    let near = hex(5, 2);
    let tiles = json!([deposit(near, "silver"), deposit(hex(7, 5), "silver")]);
    let cities = json!([
        {"owner": 1, "at": hex(2, 2), "population": 5},
        {"owner": 2, "at": hex(6, 1), "population": 5, "land": [near]}
    ]);
    let mut world = world(cities, tiles);
    world["units"] = json!([
        {"owner": 1, "id": 2, "kind": "scout", "at": hex(6, 4)},
        {"owner": 2, "id": 1, "kind": "scout", "at": hex(23, 8)}
    ]);
    let mut game = opened(&world, &without_ages());
    let seen = &game.world().map().tiles;
    assert!(seen[&near].foreign_owner.is_some() && seen.contains_key(&hex(7, 5)));
    next_round(&mut game);
    assert_eq!(wish(&game, A), None);
}

#[test]
fn a_source_listed_twice_in_a_setup_is_refused() {
    let mut world = one_city(4);
    world["sources"] = json!(["golden_age", "stone_cutting", "golden_age"]);
    let definition: WorldDefinition = serde_json::from_value(world).unwrap();
    let problem = Session::new(definition, &without_ages()).err().unwrap();
    assert!(problem.to_string().contains("sources[2]"), "{problem}");
}

#[test]
fn a_wish_in_vain_changes_after_thirty_rounds_if_there_is_another() {
    let two = json!([deposit(hex(7, 2), "silver"), deposit(hex(7, 5), "jade")]);
    let one = json!([deposit(hex(7, 2), "silver")]);
    for (tiles, second) in [(two, Some("jade")), (one, None)] {
        let mut world = far_apart(tiles);
        world["cities"].as_array_mut().unwrap().remove(1);
        world["units"] = json!([
            {"owner": 1, "id": 2, "kind": "scout", "at": hex(7, 4)},
            {"owner": 2, "id": 1, "kind": "scout", "at": hex(23, 8)}
        ]);
        let mut game = opened(&world, &without_ages());
        let mut asked = Vec::new();
        for number in 1..=40 {
            let settled = next_round(&mut game);
            let wish = settled.cities[0].asks_for;
            asked.extend(wish.map(|it| (number, it.id())));
        }
        let expected = second.map(|it| (31, it));
        let expected: Vec<_> = [(1, "silver")].into_iter().chain(expected).collect();
        assert_eq!(asked, expected);
        assert!(wish(&game, A).is_some());
    }
}

#[test]
fn a_wish_lapses_in_a_city_that_shrank_and_every_save_still_loads() {
    let mut world = far_apart(json!([deposit(hex(7, 2), "silver")]));
    world["cities"].as_array_mut().unwrap().remove(1);
    world["units"] = json!([
        {"owner": 1, "id": 2, "kind": "scout", "at": hex(7, 4)},
        {"owner": 2, "id": 1, "kind": "scout", "at": hex(23, 8)}
    ]);
    let rules = without_ages();
    let mut game = opened(&world, &rules);
    next_round(&mut game);
    assert_eq!(wish(&game, A).as_deref(), Some("silver"));
    game = edited_under(&rules, &game, |position| {
        let city = &mut position["actors"][0]["empire"]["cities"][0];
        city["population"] = json!(1);
        city["festivity"]["wish"]["until"] = json!(4);
    })
    .unwrap();
    for asks in [true, true, false, false, false] {
        assert!(city(&game, A).population < 5);
        assert_eq!(wish(&game, A).is_some(), asks);
        let reloaded = edited_under(&rules, &game, |_| {});
        assert_eq!(reloaded.err(), None);
        next_round(&mut game);
    }
}

#[test]
fn a_city_state_has_no_meter_and_no_wishes() {
    let mut world = far_apart(json!([deposit(hex(7, 2), "silver")]));
    world["cities"][3]["owner"] = json!(9);
    world["city_states"] = json!([{"actor": 9, "identity": "venice"}]);
    let mut game = opened(&world, &with_cost(3, 0, 0));
    for _ in 0..3 {
        end_turn(&mut game);
        end_turn(&mut game);
        let seen = game.world().observe();
        assert_eq!(seen.map.actor.0, 9);
        assert_eq!(seen.golden_age, None);
        assert!(seen.cities.iter().all(|city| city.wish.is_none()));
        end_turn(&mut game);
    }
}

#[test]
fn a_save_in_the_middle_of_both_continues_exactly_and_replays() {
    let rules = with_cost(5, 10, 5);
    let mut game = opened(&silver_pass(false), &rules);
    for number in 1..=9 {
        end_turn(&mut game);
        if number == 4 {
            give(&mut game, &grant()).unwrap();
        }
        end_turn(&mut game);
    }
    assert!(celebrated(&game, B));
    assert!(game.world().observe().golden_age.unwrap().turns_left > 0);
    let path = file("both");
    game.save(&path).unwrap();
    let mut resumed = Session::load(&path, &rules).unwrap();
    assert_eq!(resumed.notices(), game.notices());
    for _ in 0..25 {
        assert_eq!(next_round(&mut resumed), next_round(&mut game));
        assert_eq!(resumed.world().observe(), game.world().observe());
    }
    assert_eq!(resumed.replay(&rules).unwrap(), game.world().observe());
}

type Forgery<'a> = &'a dyn Fn(&mut Value);

#[test]
fn a_forged_age_or_celebration_is_refused() {
    let rules = rules_with(|entries| {
        let rates = &mut entries["unhappiness"]["source"]["happiness"];
        rates["slowdown_per_point"] = json!(0);
        rates["happy_in_capital"] = json!(6);
        rates["yield_loss"] = json!(0);
        entries["golden_age"]["effects"][0]["amount"]["percent"] = json!(100);
    });
    let mut world = silver_pass(false);
    world["cities"][0]["population"] = json!(8);
    world["city_center"]["food"] = json!(20);
    let mut game = opened(&world, &rules);
    for _ in 0..6 {
        next_round(&mut game);
    }
    let forge = |change: Forgery| {
        edited_under(&rules, &game, |position| {
            change(&mut position["actors"][0]["empire"])
        })
        .err()
    };
    assert_eq!(forge(&|_| {}), None);
    let age = "invalid saved golden age of seat 1";
    let celebration = "invalid saved celebration in city 2";
    let cases: [(Forgery, &str); 8] = [
        (&|it| it["meter"]["ages"] = json!(8), age),
        (
            &|it| it["effects"]["acquired"]["golden_age"] = json!(60),
            age,
        ),
        (
            &|it| it["cities"][1]["festivity"]["wish"]["until"] = json!(90),
            celebration,
        ),
        (
            &|it| it["cities"][1]["festivity"]["wish"]["until"] = json!(2),
            celebration,
        ),
        (
            &|it| it["cities"][1]["festivity"]["wish"]["luxury"] = json!("iron"),
            celebration,
        ),
        (
            &|it| it["cities"][1]["festivity"]["known"] = json!(["silver"]),
            celebration,
        ),
        (
            &|it| it["cities"][1]["festivity"]["known"] = json!(["iron"]),
            celebration,
        ),
        (
            &|it| {
                it["cities"][1]["festivity"] =
                    json!({"celebration": {"luxury": "silver", "until": 9}})
            },
            celebration,
        ),
    ];
    for (number, (change, expected)) in cases.into_iter().enumerate() {
        let problem = forge(change).unwrap_or_else(|| panic!("case {number} loads"));
        assert!(problem.contains(expected), "{expected:?} in {problem:?}");
    }
}

#[test]
fn a_save_forged_into_the_last_possible_round_is_refused() {
    let game = opened(&one_city(4), RULES);
    let forged = edited_under(RULES, &game, |position| {
        position["round"] = json!(u32::MAX);
    });
    assert!(forged.is_err());
}

#[test]
fn malformed_ages_and_celebrations_name_the_entry_and_the_field() {
    let festival = |change: Value| {
        rules_with(|entries| {
            for (field, value) in change.as_object().unwrap() {
                entries["festival"][field] = value.clone();
            }
        })
    };
    let growth = |amount: Value, more: Value| {
        let mut effect = json!({"kind": {"stat": "growth"}, "amount": amount});
        effect
            .as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        json!({"effects": [effect]})
    };
    let cases = [
        (
            rules_with(|e| e["again"] = e["golden_age"].clone()),
            "is the golden age already",
        ),
        (
            rules_with(|e| e["again"] = e["festival"].clone()),
            "is the celebration already",
        ),
        (with_cost(0, 1, 1), "nonzero"),
        (
            rules_with(|e| {
                e.as_object_mut().unwrap().remove("unhappiness");
            }),
            "entries.golden_age.source.golden_age.cost",
        ),
        (festival(json!({"effects": []})), "entries.festival.effects"),
        (
            festival(growth(json!({"flat": 5}), json!({}))),
            "entries.festival.effects[0]",
        ),
        (
            festival(growth(json!({"percent": 0}), json!({}))),
            "growth changes by a percentage",
        ),
        (
            festival(growth(
                json!({"percent": 5}),
                json!({"per": {"citizens": 3}}),
            )),
            "does not depend on a count",
        ),
        (
            festival(json!({"effects": [{"kind": {"grant": "worker"}, "amount": {"flat": 1}}]})),
            "entries.festival.effects[0]",
        ),
        (
            festival(json!({"effects": [{"kind": {"yield": "food"}, "amount": {"flat": 1}}]})),
            "a celebration only speeds growth",
        ),
        (
            festival(growth(
                json!({"percent": 5}),
                json!({"conditions": ["golden_age"]}),
            )),
            "a celebration only speeds growth",
        ),
        (
            rules_with(|e| {
                e["silver"]["effects"] =
                    json!([{"kind": {"stat": "growth"}, "amount": {"percent": 5}}]);
            }),
            "entries.silver.effects[0]",
        ),
    ];
    for (rules, expected) in cases {
        let problem = Content::load(&rules).unwrap_err();
        assert!(problem.contains(expected), "{expected:?} in {problem:?}");
    }
}

fn decisions_of_a_turn(game: &mut Session) -> Vec<Decision> {
    let mut memory = Memory::default();
    let mut turn = Turn::new(&mut memory);
    let mut decisions = Vec::new();
    loop {
        let world = game.world();
        let decision = turn.next(&world.observe(), world.rulebook());
        let is_last = decision.order == Order::EndTurn;
        if !is_last {
            game.play(ActorId(1), &decision.order).unwrap();
        }
        decisions.push(decision);
        if is_last {
            return decisions;
        }
    }
}

fn worked_and_growing(golden: bool) -> Session {
    let cities = json!([
        {"owner": 1, "at": hex(2, 2), "population": 5},
        {"owner": 1, "at": hex(8, 2), "population": 5}
    ]);
    let mut world = world(cities, json!([deposit(hex(3, 1), "silver")]));
    world["units"] = json!([
        {"owner": 1, "id": 2, "kind": "worker", "at": hex(3, 2)},
        {"owner": 2, "id": 1, "kind": "scout", "at": hex(23, 8)}
    ]);
    let sources: &[&str] = if golden {
        &["stone_cutting", "golden_age"]
    } else {
        &["stone_cutting"]
    };
    world["sources"] = json!(sources);
    opened(&world, &without_ages())
}

#[test]
fn a_rival_plans_by_what_its_cities_make_outside_an_age() {
    let [mut usual, mut golden] = [false, true].map(worked_and_growing);
    let production = |game: &Session| city(game, A).output.production;
    assert!(production(&golden) > production(&usual));
    let expected = decisions_of_a_turn(&mut usual);
    assert!(expected.len() > 3, "{expected:?}");
    assert_eq!(decisions_of_a_turn(&mut golden), expected);
}

struct Worked {
    worth: i128,
    celebration: i128,
}

fn worth_of_work(rules: &str, road: bool) -> Worked {
    let tile = json!({"at": hex(2, 1), "terrain": "hill", "resource": "silver"});
    let mut tiles = vec![tile];
    if road {
        tiles[0]["improvement"] = json!("mine");
    } else {
        tiles.extend((3..8).map(|column| json!({"at": hex(column, 2), "road": "complete"})));
    }
    let cities = json!([
        {"owner": 1, "at": hex(2, 2), "population": 5},
        {"owner": 1, "at": hex(8, 2), "population": 5}
    ]);
    let mut world = world(cities, json!(tiles));
    world["sources"] = json!(["stone_cutting"]);
    world["units"] = json!([
        {"owner": 1, "id": 2, "kind": "worker", "at": hex(3, 2)},
        {"owner": 2, "id": 1, "kind": "scout", "at": hex(23, 8)}
    ]);
    let mut game = opened(&world, rules);
    next_round(&mut game);
    let celebration = share_of_a_celebration(&city(&game, B));
    let decisions = decisions_of_a_turn(&mut game);
    let work = if road { "road at" } else { "mine at" };
    Worked {
        worth: options_of(&decisions, Goal::Improve)
            .filter(|choice| choice.option.starts_with(work))
            .map(|choice| choice.factors["yields"])
            .sum(),
        celebration,
    }
}

fn share_of_a_celebration(city: &CityView) -> i128 {
    let surplus = (city.output.food - city.food_eaten()).hundredths();
    let weight_of_food = 3;
    let turns_a_choice_pays = 40;
    surplus * weight_of_food * 25 * 10 / 100 / turns_a_choice_pays
}

fn options_of(decisions: &[Decision], goal: Goal) -> impl Iterator<Item = &Choice> {
    let mut decisions = decisions.iter();
    let decision = decisions.find(|it| it.goal == goal);
    decision
        .unwrap_or_else(|| panic!("no {goal:?}"))
        .options
        .iter()
}

fn without_wishes() -> String {
    rules_with(|entries| {
        entries.as_object_mut().unwrap().remove("festival");
    })
}

#[test]
fn a_rival_values_the_mine_and_the_road_that_grant_a_wish() {
    for road in [false, true] {
        let without = worth_of_work(&without_wishes(), road);
        let with = worth_of_work(&rules_with(|_| {}), road);
        assert!(without.worth > 0 && with.celebration > 0);
        assert_eq!(with.worth - without.worth, with.celebration);
    }
}

#[test]
fn a_rival_values_the_hex_and_the_site_that_grant_a_wish() {
    let near_the_settler = deposit(hex(3, 7), "silver");
    let for_sale = deposit(hex(4, 2), "silver");
    let joined = (3..8).map(|column| json!({"at": hex(column, 2), "road": "complete"}));
    let joined: Vec<_> = joined.collect();
    for (tile, goal, factor, share) in [
        (near_the_settler, Goal::Settle, "happiness", 1),
        (for_sale, Goal::Claim, "gain", 40),
    ] {
        let mut tiles = joined.clone();
        tiles.retain(|other| other["at"] != tile["at"]);
        let mut tile = tile;
        tile["road"] = json!("complete");
        tiles.push(tile);
        let cities = json!([
            {"owner": 1, "at": hex(2, 2), "population": 5},
            {"owner": 1, "at": hex(8, 2), "population": 5}
        ]);
        let mut world = world(cities, json!(tiles));
        world["city_center"]["food"] = json!(20);
        world["units"].as_array_mut().unwrap().push(json!(
            {"owner": 1, "id": 2, "kind": "scout", "at": hex(3, 5)}
        ));
        let value = |rules: &str| {
            let mut game = opened(&world, rules);
            next_round(&mut game);
            game = edited_under(rules, &game, |position| {
                position["actors"][0]["empire"]["gold"] = json!(1000);
            })
            .unwrap();
            let asking = [A, B].map(|id| city(&game, id));
            let asking = asking.iter().filter(|city| city.wish.is_some());
            let celebrations: i128 = asking.map(share_of_a_celebration).sum();
            let decisions = decisions_of_a_turn(&mut game);
            let best = options_of(&decisions, goal).map(|choice| choice.factors[factor]);
            (best.max().unwrap(), celebrations)
        };
        let (without, _) = value(&without_wishes());
        let (with, celebrations) = value(&rules_with(|_| {}));
        assert!(celebrations > 0);
        assert_eq!(with - without, celebrations * share, "{goal:?}");
    }
}

#[test]
fn the_marks_for_a_settler_do_not_move_with_an_age() {
    let fields = [hex(8, 6), hex(9, 5), hex(9, 7), hex(10, 6), hex(8, 5)];
    let quarries = [hex(15, 6), hex(16, 5), hex(16, 7), hex(17, 6), hex(15, 5)];
    let fields = fields.map(|at| json!({"at": at, "yields": {"food": 10}}));
    let quarries = quarries.map(|at| json!({"at": at, "yields": {"production": 9}}));
    let tiles = [fields, quarries].concat();
    let mut world = world(
        json!([{"owner": 1, "at": hex(2, 2), "population": 5}]),
        json!(tiles),
    );
    world["settler"]["at"] = json!(hex(12, 6));
    world["units"] = json!([
        {"owner": 1, "id": 2, "kind": "scout", "at": hex(9, 6)},
        {"owner": 1, "id": 3, "kind": "scout", "at": hex(16, 6)},
        {"owner": 2, "id": 1, "kind": "scout", "at": hex(23, 0)}
    ]);
    let mut marks = |sources: &[&str]| {
        world["sources"] = json!(sources);
        let game = opened(&world, &without_ages());
        let world = game.world();
        let seen = world.observe();
        let mut units = seen.map.units.iter();
        let settler = units.find(|it| it.kind == UnitKind::Settler).unwrap();
        let journeys = seen.map.journeys(*settler);
        let book = world.rulebook();
        let sites = sites_worth_settling(&seen, book, &journeys, &BTreeSet::new());
        (sites, best_known_site(&seen, book, &Memory::default()))
    };
    let usual = marks(&[]);
    assert!(usual.0.len() > 1 && usual.1.is_some());
    assert_eq!(marks(&["golden_age"]), usual);
}

#[test]
fn a_rival_values_contentment_more_when_it_fills_a_meter() {
    let worth_of_a_festival_ground = |rules: String| {
        let mut game = opened(&one_city(8), &rules);
        let decisions = decisions_of_a_turn(&mut game);
        let mut produce = decisions.iter().filter(|it| it.goal == Goal::Produce);
        let options = &produce.next().unwrap().options;
        let arena = options.iter().find(|it| it.option == "arena").unwrap();
        arena.factors["gain"]
    };
    let with_an_arena = |cost: Value| {
        rules_with(|entries| {
            entries["golden_age"]["source"]["golden_age"]["cost"] = cost;
            entries["arena"] = json!({
                "source": {"building": {"cost": 60}},
                "effects": [{"kind": {"stat": "happiness"}, "amount": {"flat": 3}}]
            });
        })
    };
    let [dear, cheap] = [60_000, 60].map(|first| {
        let cost = json!({"first": first, "more_each_time": 0, "percent_per_city": 0});
        worth_of_a_festival_ground(with_an_arena(cost))
    });
    assert!(cheap > dear, "{cheap} and {dear}");
}

const MEASURED_SEEDS: std::ops::RangeInclusive<u64> = 1..=8;
const MEASURED_ROUNDS: u32 = 130;

#[derive(Default)]
struct Pace {
    ages: Vec<Vec<u32>>,
    surplus: BTreeMap<u32, Vec<i64>>,
    celebrations: BTreeMap<u32, usize>,
    asking: BTreeMap<u32, [usize; 2]>,
}

fn pace_of(seed: u64) -> Pace {
    let mut game = Session::campaign(SHIPPED, seed).unwrap();
    let mut memory = Memory::default();
    let mut pace = Pace {
        ages: vec![Vec::new(); 8],
        ..Pace::default()
    };
    let mut points = [0; 8];
    for round in 1..=MEASURED_ROUNDS {
        play_human(&mut game, &mut memory);
        let position = serde_json::to_value(game.world().position()).unwrap();
        let seats = position["actors"].as_array().unwrap().iter().take(8);
        for (seat, actor) in seats.enumerate() {
            let empire = &actor["empire"];
            let ages = empire["meter"]["ages"].as_u64().unwrap_or_default() as usize;
            let now = empire["meter"]["points"].as_i64().unwrap_or_default();
            if ages > pace.ages[seat].len() {
                pace.ages[seat].push(round);
            } else if round % 10 == 0 {
                pace.surplus
                    .entry(round)
                    .or_default()
                    .push(now - points[seat]);
            }
            points[seat] = now;
            for city in empire["cities"].as_array().unwrap() {
                let festivity = &city["festivity"];
                let until = festivity["celebration"]["until"].as_u64();
                let decade = round / 10 * 10;
                if until == Some(u64::from(round) + 10) {
                    *pace.celebrations.entry(decade).or_default() += 1;
                }
                if round % 10 == 0 {
                    let [asking, all] = pace.asking.entry(round).or_default();
                    *asking += usize::from(festivity["wish"].is_object());
                    *all += 1;
                }
            }
        }
    }
    pace
}

#[test]
#[ignore = "takes a minute in a release build"]
fn measure_the_pace_of_ages_and_celebrations() {
    let paces: Vec<_> = thread::scope(|scope| {
        let games: Vec<_> = MEASURED_SEEDS
            .map(|seed| scope.spawn(move || pace_of(seed)))
            .collect();
        games.into_iter().map(|it| it.join().unwrap()).collect()
    });
    for number in 0..4 {
        let begun = paces.iter().flat_map(|pace| &pace.ages);
        let mut begun: Vec<_> = begun.filter_map(|ages| ages.get(number)).collect();
        begun.sort();
        println!(
            "age {}: {} of 64 empires, {begun:?}",
            number + 1,
            begun.len()
        );
    }
    for round in (10..=MEASURED_ROUNDS).step_by(10) {
        let gained = paces.iter().filter_map(|pace| pace.surplus.get(&round));
        let mut gained: Vec<_> = gained.flatten().copied().collect();
        gained.sort();
        let [low, middle, high] = [1, 2, 3].map(|part| gained[gained.len() * part / 4]);
        let of = |counts: fn(&Pace, u32) -> usize| {
            paces.iter().map(|pace| counts(pace, round)).sum::<usize>()
        };
        let begun = of(|pace, round| pace.celebrations.get(&round).copied().unwrap_or_default());
        let asking = of(|pace, round| pace.asking[&round][0]);
        let cities = of(|pace, round| pace.asking[&round][1]);
        println!(
            "round {round}: surplus {low} / {middle} / {high}, \
             {asking} of {cities} cities ask, {begun} celebrations in ten rounds"
        );
    }
}
