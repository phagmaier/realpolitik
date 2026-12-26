#[allow(dead_code)]
mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::{RULES, assert_rejected, lab, printed, run_text};
use serde_json::{Value, json};
use session::Session;
use sim::{
    ActorId, Blocked, CityId, CityReport, CityView, Connection, Event, LinkChange, LinkCondition,
    LinkId, Order, Refusal, Resource, Settlement, Stock, UnitKind, WorldDefinition,
};

const A: CityId = CityId(1);
const B: CityId = CityId(2);

fn fixture_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/closed-pass.json")
}

fn fixture() -> Value {
    serde_json::from_str(&fs::read_to_string(fixture_path()).unwrap()).unwrap()
}

fn path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("passage-{name}.json"))
}

fn opened(world: &Value) -> Session {
    let world: WorldDefinition = serde_json::from_value(world.clone()).unwrap();
    Session::new(world, RULES).unwrap()
}

fn give(game: &mut Session, order: &Value) -> Result<Vec<Event>, Refusal> {
    let order: Order = serde_json::from_value(order.clone()).unwrap();
    let actor = game.world().map().actor;
    game.play(actor, &order).map(|committed| committed.events)
}

fn end_turn(game: &mut Session) -> Settlement {
    match give(game, &json!("end_turn")).unwrap().pop() {
        Some(Event::Settled(settlement)) => settlement,
        other => panic!("expected a settlement, got {other:?}"),
    }
}

fn next_round(game: &mut Session, rival_orders: &[Value]) -> Settlement {
    end_turn(game);
    for order in rival_orders {
        give(game, order).unwrap();
    }
    end_turn(game)
}

fn withdraw() -> Value {
    json!({"withdraw_passage": {"link": "p2", "empire": 1}})
}

fn grant() -> Value {
    json!({"grant_passage": {"link": "p2", "empire": 1}})
}

fn set(link: &str, condition: &str) -> Value {
    json!({"set_link": {"link": link, "condition": condition}})
}

fn link(id: &str) -> LinkId {
    LinkId(id.into())
}

fn preview(game: &Session, id: &str, change: LinkChange) -> Result<Vec<CityView>, Refusal> {
    let world = game.world();
    world
        .observe()
        .preview_link(world.rulebook(), &link(id), change)
}

fn connection(game: &Session) -> Value {
    json!(game.world().inspect_city(B).unwrap().connection)
}

fn connected(cost: u32, links: &[&str]) -> Value {
    json!({"connected": {"cost": cost, "links": links}})
}

fn isolated(unhappy: u32, blocked_by: &[&str]) -> Value {
    json!({"isolated": {"unhappy": unhappy, "blocked_by": blocked_by}})
}

fn iron() -> Resource {
    Resource::named("iron")
}

fn stock([supply, used, spare, short]: [u32; 4]) -> Stock {
    Stock {
        supply,
        used,
        spare,
        short,
    }
}

fn iron_of(game: &Session) -> [Stock; 2] {
    [A, B].map(|city| game.world().inspect_city(city).unwrap().resources[&iron()])
}

fn make(city: CityId, queue: &[&str]) -> Value {
    json!({"set_production": {"city": city, "queue": queue}})
}

fn mine_at_b(world: &mut Value) {
    let tiles = world["map"]["tiles"].as_array_mut().unwrap();
    let hill = json!({"column": 9, "row": 2});
    let tile = tiles.iter_mut().find(|tile| tile["at"] == hill).unwrap();
    tile["terrain"] = json!("hill");
    tile["improvement"] = json!("mine");
    tile["resource"] = json!("iron");
}

fn swordsmen_at_a(world: &mut Value, count: u16) {
    let units = world["units"].as_array_mut().unwrap();
    for number in 0..count {
        let at = json!({"column": 1 + number, "row": 4});
        units.push(json!({"owner": 1, "id": 20 + number, "kind": "swordsman", "at": at}));
    }
}

fn swordsmen(game: &Session) -> usize {
    let units = &game.world().map().units;
    let swordsmen = units.iter().filter(|unit| unit.kind == UnitKind::Swordsman);
    swordsmen.count()
}

fn short_of_iron() -> Option<Blocked> {
    Some(Blocked {
        product: "swordsman".into(),
        reason: Refusal::NoResource(iron()),
    })
}

fn made(report: &CityReport) -> [i128; 3] {
    let quantities = [
        report.production_added,
        report.production_lost,
        report.production_stored,
    ];
    quantities.map(|quantity| quantity.hundredths() / 100)
}

fn everything(game: &Session) -> [Value; 2] {
    let world = game.world();
    [json!(world.observe()), json!(world.position())]
}

#[test]
fn every_step_matches_the_table() {
    let results: Vec<Value> =
        serde_json::from_value(printed(common::run_lab(&fixture_path()))).unwrap();
    let mut science = 0;
    let rows: Vec<_> = results
        .iter()
        .filter_map(|result| result["outcome"]["accepted"].as_array())
        .flatten()
        .filter_map(|event| event.get("settled"))
        .filter(|settlement| settlement["actor"] == 1)
        .map(|settlement| {
            let city = &settlement["cities"][1];
            science += settlement["research"]["science"].as_i64().unwrap();
            let totals = [
                city["production_stored"].as_i64().unwrap(),
                science,
                settlement["gold"].as_i64().unwrap(),
            ];
            assert_eq!(settlement["cities"][0]["connection"], connected(0, &[]));
            let iron = city["resources"]["iron"]["supply"].as_u64().unwrap();
            (city["connection"].clone(), iron, totals)
        })
        .collect();
    assert_eq!(
        rows,
        [
            (connected(2, &["p1", "p2"]), 2, [3, 2, 4]),
            (isolated(2, &["p2"]), 0, [6, 4, 4]),
            (connected(4, &["q1", "q2"]), 2, [9, 6, 8]),
            (connected(2, &["p1", "p2"]), 2, [12, 8, 12]),
        ]
    );
    let last = &results.last().unwrap()["outcome"]["observed"];
    assert_eq!(last["research"]["progress"]["furrows"], 8);
    assert_eq!(last["cities"][1]["population"], 6);
}

#[test]
fn looking_and_refused_closures_change_nothing() {
    let mut game = opened(&fixture()["world"]);
    next_round(&mut game, &[]);
    let before = everything(&game);
    let first = preview(&game, "p2", LinkChange::Passage(false)).unwrap();
    assert_eq!(
        first,
        preview(&game, "p2", LinkChange::Passage(false)).unwrap()
    );
    assert_eq!(
        game.world().preview_settlement(),
        game.world().preview_settlement()
    );
    let not_yours = Refusal::NotController(link("p2"));
    for order in [withdraw(), grant(), set("p2", "damaged")] {
        assert_eq!(give(&mut game, &order), Err(not_yours.clone()));
        assert_eq!(everything(&game), before);
    }
    let open = next_round(&mut game, &[]);
    assert_eq!(
        json!(open.cities[1].connection),
        connected(2, &["p1", "p2"])
    );
    assert_eq!(open.gold.hundredths(), 800);
}

#[test]
fn a_preview_shows_the_whole_city_as_the_change_then_leaves_it() {
    let mut game = opened(&fixture()["world"]);
    let closed = preview(&game, "p2", LinkChange::Passage(false)).unwrap();
    let [closed] = &closed[..] else {
        panic!("only B depends on the pass: {closed:?}")
    };
    assert_eq!(json!(closed.connection), isolated(2, &["p2"]));
    assert_eq!(closed.output.gold.hundredths(), 0);
    assert_eq!(closed.output.production.hundredths(), 300);
    assert_eq!(
        preview(&game, "q1", LinkChange::Condition(LinkCondition::Damaged)),
        Ok(vec![])
    );
    assert_eq!(preview(&game, "p1", LinkChange::Passage(false)), Ok(vec![]));

    end_turn(&mut game);
    assert_eq!(preview(&game, "p2", LinkChange::Passage(false)), Ok(vec![]));
    give(&mut game, &withdraw()).unwrap();
    end_turn(&mut game);
    let now = game.world().inspect_city(B).unwrap();
    assert_eq!(
        (&now.connection, now.output),
        (&closed.connection, closed.output)
    );

    let bypass = preview(&game, "q2", LinkChange::Condition(LinkCondition::Complete)).unwrap();
    give(&mut game, &set("q2", "complete")).unwrap();
    assert_eq!(bypass, [game.world().inspect_city(B).unwrap()]);
    assert_eq!(json!(bypass[0].connection), connected(4, &["q1", "q2"]));

    let reopened = preview(&game, "p2", LinkChange::Passage(true)).unwrap();
    assert_eq!(json!(reopened[0].connection), connected(2, &["p1", "p2"]));
}

#[test]
fn connection_gold_follows_the_size_of_the_city_in_ledgers_and_forecasts() {
    let game = opened(&fixture()["world"]);
    let seen = game.world().observe();
    let gold = |city: &CityView| city.output.gold.hundredths();
    let lines = json!(seen.cities[1].sources);
    let paid =
        |amount| json!({"source": "connection", "yield": "gold", "amount": {"flat": amount}});
    let lines: Vec<_> = lines
        .as_array()
        .unwrap()
        .iter()
        .filter(|line| line["yield"] == "gold")
        .cloned()
        .collect();
    assert_eq!(lines, [paid(2), paid(2)]);
    assert_eq!((gold(&seen.cities[0]), gold(&seen.cities[1])), (0, 400));

    let book = game.world().rulebook();
    let trained = seen
        .preview_product(book, &seen.cities[1], "settler")
        .unwrap();
    assert_eq!((gold(&trained.without), gold(&trained.with)), (400, 300));
}

#[test]
fn a_bypass_finished_before_the_closure_misses_and_repeats_no_payment() {
    let mut game = opened(&fixture()["world"]);
    give(&mut game, &set("q2", "complete")).unwrap();
    assert_eq!(connection(&game), connected(2, &["p1", "p2"]));
    let mut totals = Vec::new();
    for rival_orders in [vec![], vec![withdraw()], vec![], vec![grant()]] {
        let settled = next_round(&mut game, &rival_orders);
        let city = &settled.cities[1];
        totals.push((
            json!(city.connection),
            settled.gold.hundredths() / 100,
            city.production_stored.hundredths() / 100,
        ));
    }
    let [pass, bypass] = [connected(2, &["p1", "p2"]), connected(4, &["q1", "q2"])];
    assert_eq!(
        totals,
        [
            (pass.clone(), 4, 0),
            (bypass.clone(), 8, 0),
            (bypass, 12, 0),
            (pass, 16, 0)
        ]
    );
}

#[test]
fn a_unit_cut_off_from_its_iron_waits_with_it_and_finishes_once() {
    let mut game = opened(&fixture()["world"]);
    let refused = Err(Refusal::NoResource(iron()));
    let three = ["swordsman"; 3];
    assert_eq!(give(&mut game, &make(B, &three)), refused);
    give(&mut game, &make(B, &["swordsman", "storehouse"])).unwrap();
    assert_eq!(iron_of(&game), [stock([2, 1, 1, 0]); 2]);
    for stored in [3, 6] {
        let report = &next_round(&mut game, &[]).cities[1];
        assert_eq!((made(report), &report.blocked), ([3, 0, stored], &None));
    }

    let cut = next_round(&mut game, &[withdraw()]);
    assert_eq!(made(&cut.cities[1]), [0, 3, 0]);
    assert_eq!(cut.cities[1].blocked, short_of_iron());
    assert_eq!(iron_of(&game), [stock([2, 1, 1, 0]), stock([0, 0, 0, 1])]);
    let city = game.world().inspect_city(B).unwrap();
    let book = game.world().rulebook();
    assert_eq!(city.progress["swordsman"].hundredths(), 600);
    assert_eq!(book.turns_to_finish(&city, "swordsman"), None);
    assert_eq!(give(&mut game, &make(A, &three[..2])), refused);

    give(&mut game, &make(B, &["storehouse", "swordsman"])).unwrap();
    let elsewhere = next_round(&mut game, &[]);
    assert_eq!(made(&elsewhere.cities[1]), [3, 0, 3]);
    assert_eq!(iron_of(&game)[0], stock([2, 1, 1, 0]));

    let save = path("waiting");
    game.save(&save).unwrap();
    let mut resumed = Session::load(&save, RULES).unwrap();
    assert_eq!(resumed.replay(RULES).unwrap(), game.world().observe());
    for game in [&mut game, &mut resumed] {
        next_round(game, &[grant()]);
        give(game, &make(B, &["swordsman", "storehouse"])).unwrap();
        for stored in (9..30).step_by(3) {
            assert_eq!(made(&next_round(game, &[]).cities[1]), [3, 0, stored]);
        }
        let done = next_round(game, &[]);
        assert_eq!(done.cities[1].completed.as_deref(), Some("swordsman"));
        let [soldier] = &done.spawned[..] else {
            panic!("one swordsman: {:?}", done.spawned)
        };
        assert_eq!(
            (soldier.kind, soldier.supplied_by),
            (UnitKind::Swordsman, Some(B))
        );
        for _ in 0..3 {
            assert_eq!(next_round(game, &[]).spawned, []);
        }
        assert_eq!(swordsmen(game), 1);
        assert_eq!(iron_of(game), [stock([2, 1, 1, 0]); 2]);
    }
    assert_eq!(everything(&game), everything(&resumed));
}

#[test]
fn taking_a_unit_out_of_the_queue_frees_its_iron_and_keeps_its_progress() {
    let mut game = opened(&fixture()["world"]);
    give(&mut game, &make(B, &["swordsman"; 2])).unwrap();
    assert_eq!(iron_of(&game)[0], stock([2, 2, 0, 0]));
    let refused = Err(Refusal::NoResource(iron()));
    assert_eq!(give(&mut game, &make(A, &["swordsman"])), refused);
    next_round(&mut game, &[]);
    give(&mut game, &make(B, &[])).unwrap();
    assert_eq!(iron_of(&game)[0], stock([2, 0, 2, 0]));
    give(&mut game, &make(A, &["swordsman"; 2])).unwrap();
    assert_eq!(give(&mut game, &make(B, &["swordsman"])), refused);
    let city = game.world().inspect_city(B).unwrap();
    assert_eq!(city.progress["swordsman"].hundredths(), 300);
}

#[test]
fn a_mine_of_its_own_serves_a_city_that_is_cut_off_and_nobody_else() {
    let mut world = fixture()["world"].clone();
    mine_at_b(&mut world);
    swordsmen_at_a(&mut world, 1);
    let mut game = opened(&world);
    assert_eq!(iron_of(&game), [stock([3, 1, 2, 0]); 2]);
    let closed = preview(&game, "p2", LinkChange::Passage(false)).unwrap();
    let now = [stock([2, 1, 1, 0]), stock([1, 0, 1, 0])];
    let promised: Vec<_> = closed.iter().map(|city| city.resources[&iron()]).collect();
    assert_eq!(promised, now);

    next_round(&mut game, &[withdraw()]);
    assert_eq!(iron_of(&game), now);
    let refused = Err(Refusal::NoResource(iron()));
    let two = ["swordsman"; 2];
    for city in [A, B] {
        assert_eq!(give(&mut game, &make(city, &two)), refused);
        give(&mut game, &make(city, &two[..1])).unwrap();
    }
    assert_eq!(iron_of(&game), [stock([2, 2, 0, 0]), stock([1, 1, 0, 0])]);
    let working = next_round(&mut game, &[]);
    assert_eq!(made(&working.cities[1]), [3, 0, 3]);
    next_round(&mut game, &[grant()]);
    assert_eq!(iron_of(&game), [stock([3, 3, 0, 0]); 2]);
}

#[test]
fn a_withheld_mine_leaves_the_rest_short_without_promising_its_iron_twice() {
    let mut world = fixture()["world"].clone();
    mine_at_b(&mut world);
    swordsmen_at_a(&mut world, 2);
    world["cities"][0]["buildings"] = json!(["workshop"]);
    let mut game = opened(&world);
    give(&mut game, &make(A, &["swordsman"])).unwrap();
    assert_eq!(made(&next_round(&mut game, &[]).cities[0]), [3, 0, 3]);

    let forecast = preview(&game, "p2", LinkChange::Passage(false)).unwrap();
    let cut = next_round(&mut game, &[withdraw()]);
    let short = [stock([2, 3, 0, 1]), stock([1, 0, 0, 0])];
    assert_eq!(iron_of(&game), short);
    let forecast: Vec<_> = forecast
        .iter()
        .map(|city| city.resources[&iron()])
        .collect();
    assert_eq!(forecast, short);
    assert_eq!(cut.cities[0].blocked, short_of_iron());
    assert_eq!(made(&cut.cities[0]), [0, 3, 0]);
    assert_eq!(swordsmen(&game), 2);
    let refused = Err(Refusal::NoResource(iron()));
    assert_eq!(give(&mut game, &make(B, &["swordsman"])), refused);

    give(&mut game, &make(A, &["storehouse", "swordsman"])).unwrap();
    assert_eq!(made(&next_round(&mut game, &[]).cities[0]), [3, 0, 3]);
    next_round(&mut game, &[grant()]);
    assert_eq!(iron_of(&game), [stock([3, 3, 0, 0]); 2]);
    give(&mut game, &make(A, &["swordsman"])).unwrap();
    assert_eq!(made(&next_round(&mut game, &[]).cities[0]), [3, 0, 6]);
}

#[test]
fn equal_paths_are_chosen_by_length_then_by_link_id_whatever_the_input_order() {
    let mut world = fixture()["world"].clone();
    let links = &mut world["map"]["links"];
    links[3]["condition"] = json!("complete");
    for index in [2, 3] {
        links[index]["cost"] = json!(1);
    }
    let links = links.as_array().unwrap().clone();
    for turn in 0..links.len() {
        for reversed in [false, true] {
            let mut order = links.clone();
            order.rotate_left(turn);
            if reversed {
                order.reverse();
                for link in &mut order {
                    link["ends"].as_array_mut().unwrap().reverse();
                }
            }
            world["map"]["links"] = json!(order);
            assert_eq!(connection(&opened(&world)), connected(2, &["p1", "p2"]));
        }
    }
    let mut direct = links[0].clone();
    direct["id"] = json!("z");
    direct["ends"][1] = links[1]["ends"][1].clone();
    direct["cost"] = json!(2);
    world["map"]["links"].as_array_mut().unwrap().push(direct);
    assert_eq!(connection(&opened(&world)), connected(2, &["z"]));
}

#[test]
fn damage_to_either_remaining_link_isolates_and_repair_reconnects() {
    let mut game = opened(&fixture()["world"]);
    give(&mut game, &set("q2", "complete")).unwrap();
    next_round(&mut game, &[withdraw()]);
    let bypass = connected(4, &["q1", "q2"]);
    for remaining in ["q1", "q2"] {
        assert_eq!(connection(&game), bypass);
        give(&mut game, &set(remaining, "damaged")).unwrap();
        assert_eq!(connection(&game), isolated(2, &["p2"]));
        let gold = game.world().observe().gold;
        assert_eq!(next_round(&mut game, &[]).gold, gold);
        give(&mut game, &set(remaining, "complete")).unwrap();
    }
    assert_eq!(connection(&game), bypass);

    give(&mut game, &set("p1", "damaged")).unwrap();
    give(&mut game, &set("q1", "damaged")).unwrap();
    assert_eq!(connection(&game), isolated(2, &["q1"]));
}

#[test]
fn a_link_changes_only_the_way_work_or_damage_could_change_it() {
    let mut game = opened(&fixture()["world"]);
    let is = |id: &str, condition| {
        Err(Refusal::LinkIs {
            link: link(id),
            condition,
        })
    };
    for (id, wanted, now) in [
        ("p1", "complete", LinkCondition::Complete),
        ("p1", "unbuilt", LinkCondition::Complete),
        ("q2", "damaged", LinkCondition::Unbuilt),
        ("q2", "unbuilt", LinkCondition::Unbuilt),
    ] {
        assert_eq!(give(&mut game, &set(id, wanted)), is(id, now));
    }
    give(&mut game, &set("q1", "damaged")).unwrap();
    assert_eq!(
        give(&mut game, &set("q1", "damaged")),
        is("q1", LinkCondition::Damaged)
    );
}

#[test]
fn a_grant_that_ends_isolates_without_an_order_and_the_forecast_says_so() {
    let mut world = fixture()["world"].clone();
    world["passage_rights"][0]["until"] = json!(3);
    let mut game = opened(&world);
    let first = next_round(&mut game, &[]);
    assert_eq!(
        json!(first.cities[1].connection),
        connected(2, &["p1", "p2"])
    );
    let forecast = game.world().preview_settlement();
    let second = next_round(&mut game, &[]);
    assert_eq!(second, forecast);
    assert_eq!(json!(second.cities[1].connection), isolated(2, &["p2"]));
    assert_eq!(
        (first.gold.hundredths(), second.gold.hundredths()),
        (400, 400)
    );
    assert_eq!(json!(game.world().observe().passage_rights), json!([]));

    end_turn(&mut game);
    let until = |round: u32| json!({"grant_passage": {"link": "p2", "empire": 1, "until": round}});
    assert_eq!(give(&mut game, &until(3)), Err(Refusal::RoundBegan(3)));
    let open = connected(2, &["p1", "p2"]);
    give(&mut game, &until(4)).unwrap();
    give(&mut game, &until(5)).unwrap();
    end_turn(&mut game);
    assert_eq!(connection(&game), open);
    next_round(&mut game, &[until(9), until(6)]);
    assert_eq!(connection(&game), open);
    next_round(&mut game, &[]);
    assert_eq!(connection(&game), isolated(2, &["p2"]));
}

#[test]
fn every_third_citizen_pays_while_connected_and_is_unhappy_while_not() {
    for (population, gold, unhappy) in [(1, 2, 0), (2, 2, 0), (3, 3, 1), (5, 3, 1), (7, 4, 2)] {
        let mut world = fixture()["world"].clone();
        world["cities"][1]["population"] = json!(population);
        let game = opened(&world);
        let city = game.world().inspect_city(B).unwrap();
        assert_eq!(city.output.gold.hundredths(), gold * 100);
        let cut = preview(&game, "p2", LinkChange::Passage(false)).unwrap();
        assert_eq!(json!(cut[0].connection), isolated(unhappy, &["p2"]));
        assert_eq!(cut[0].output.gold.hundredths(), 0);
    }
}

#[test]
fn a_save_after_the_closure_resumes_and_replays_like_uninterrupted_play() {
    let save = path("closed");
    let whole = printed(common::run_lab(&fixture_path()));
    let mut run = lab();
    run.arg("run").arg(fixture_path()).arg("--save").arg(&save);
    let played = printed(run.args(["--at-round", "3"]).output().unwrap());
    let done = played.as_array().unwrap().len();
    let resumed = printed(
        lab()
            .arg("resume")
            .arg(&save)
            .arg(fixture_path())
            .output()
            .unwrap(),
    );
    assert_eq!(
        resumed.as_array().unwrap()[..],
        whole.as_array().unwrap()[done..]
    );
    let observed = printed(lab().arg("resume").arg(&save).output().unwrap());
    assert_eq!(observed["cities"][1]["connection"], isolated(2, &["p2"]));
    assert_eq!(
        printed(lab().arg("replay").arg(&save).output().unwrap()),
        observed
    );
}

fn far_road() -> Value {
    let hex = |column: u16, row: u16| json!({"column": column, "row": row});
    let mut world = fixture()["world"].clone();
    world["map"]["columns"] = json!(14);
    world["map"]["rows"] = json!(9);
    world["map"]["links"] = json!([
        {"id": "a", "ends": [hex(2, 2), hex(5, 8)], "cost": 6, "controller": 1},
        {"id": "b", "ends": [hex(9, 8), hex(8, 2)], "cost": 6, "controller": 1},
        {"id": "s", "ends": [hex(5, 8), hex(9, 8)], "cost": 4}
    ]);
    world["passage_rights"] = json!([]);
    world["units"] = json!([
        {"owner": 1, "id": 2, "kind": "scout", "at": hex(2, 8)},
        {"owner": 2, "id": 1, "kind": "warrior", "at": hex(10, 8)}
    ]);
    world
}

fn walk(steps: &[u16]) -> Value {
    let path: Vec<_> = steps
        .iter()
        .map(|column| json!({"column": column, "row": 8}))
        .collect();
    json!({"move": {"unit": 2, "path": path}})
}

#[test]
fn a_road_out_of_sight_changes_no_report_preview_or_refusal() {
    let mut world = far_road();
    let mut with = opened(&world);
    world["map"]["links"].as_array_mut().unwrap().pop();
    let mut without = opened(&world);
    for _ in 0..2 {
        assert_eq!(with.world().observe(), without.world().observe());
        assert_eq!(connection(&with), isolated(2, &[]));
        let change = LinkChange::Condition(LinkCondition::Damaged);
        let nothing = Err(Refusal::NoSuchLink(link("s")));
        assert_eq!(preview(&with, "s", change), nothing);
        assert_eq!(preview(&without, "s", change), nothing);
        for order in [
            set("s", "damaged"),
            json!({"grant_passage": {"link": "s", "empire": 2}}),
        ] {
            let refusal = give(&mut with, &order).unwrap_err();
            assert_eq!(refusal, Refusal::NoSuchLink(link("s")));
            assert_eq!(give(&mut without, &order), Err(refusal));
        }
        assert_eq!(next_round(&mut with, &[]), next_round(&mut without, &[]));
    }
}

#[test]
fn a_used_road_gives_notice_of_damage_but_an_unseen_repair_does_not() {
    let mut game = opened(&far_road());
    give(&mut game, &walk(&[3, 2, 1, 0])).unwrap();
    let open = connected(16, &["a", "s", "b"]);
    assert_eq!(connection(&game), open);
    assert_eq!(json!(next_round(&mut game, &[]).cities[1].connection), open);

    let cut = next_round(&mut game, &[set("s", "damaged")]);
    assert_eq!(json!(cut.cities[1].connection), isolated(2, &["s"]));
    next_round(&mut game, &[set("s", "complete")]);
    assert_eq!(connection(&game), isolated(2, &["s"]));
    assert_eq!(
        give(&mut game, &set("s", "complete")),
        Err(Refusal::LinkOutOfSight(link("s")))
    );
    let hoped = preview(&game, "s", LinkChange::Condition(LinkCondition::Complete)).unwrap();
    assert_eq!(json!(hoped[0].connection), open);

    let save = path("remembered");
    game.save(&save).unwrap();
    let loaded = Session::load(&save, RULES).unwrap();
    assert_eq!(everything(&loaded), everything(&game));
    assert_eq!(json!(loaded.replay(RULES).unwrap()), everything(&game)[0]);

    give(&mut game, &walk(&[1, 2, 3])).unwrap();
    assert_eq!(connection(&game), open);
}

#[test]
fn a_route_that_relies_on_an_old_report_is_marked_uncertain() {
    let mut world = far_road();
    world["map"]["links"][0]["condition"] = json!("damaged");
    let mut game = opened(&world);
    give(&mut game, &walk(&[3, 2, 1, 0])).unwrap();
    let repaired = LinkChange::Condition(LinkCondition::Complete);
    let seen_now = preview(&game, "a", repaired).unwrap();
    assert_eq!(
        json!(seen_now[0].connection),
        connected(16, &["a", "s", "b"])
    );

    next_round(&mut game, &[set("s", "damaged")]);
    let mut remembered = connected(16, &["a", "s", "b"]);
    remembered["connected"]["uncertain"] = json!(true);
    assert_eq!(
        json!(preview(&game, "a", repaired).unwrap()[0].connection),
        remembered
    );
    give(&mut game, &set("a", "complete")).unwrap();
    assert_eq!(connection(&game), isolated(2, &["s"]));
}

#[test]
fn work_and_damage_out_of_sight_are_known_to_the_empire_that_ordered_them() {
    let mut game = opened(&far_road());
    give(&mut game, &walk(&[3, 2, 1, 0])).unwrap();
    let open = connected(16, &["a", "s", "b"]);
    next_round(&mut game, &[set("s", "damaged")]);
    assert_eq!(connection(&game), isolated(2, &["s"]));

    for (change, now, expected) in [
        ("complete", LinkCondition::Complete, open.clone()),
        ("damaged", LinkCondition::Damaged, isolated(2, &["s"])),
        ("complete", LinkCondition::Complete, open.clone()),
    ] {
        give(&mut game, &set("s", change)).unwrap();
        assert_eq!(connection(&game), expected);
        let again = Refusal::LinkIs {
            link: link("s"),
            condition: now,
        };
        assert_eq!(give(&mut game, &set("s", change)), Err(again));
    }
    let settled = next_round(&mut game, &[]);
    assert_eq!(json!(settled.cities[1].connection), open);
}

#[test]
fn a_seat_that_has_not_played_yet_remembers_nothing() {
    let mut world = fixture()["world"].clone();
    world["map"]["links"][2]["controller"] = json!(1);
    world["map"]["links"][3] = json!({
        "id": "q2",
        "ends": [{"column": 5, "row": 4}, {"column": 8, "row": 2}],
        "cost": 2,
        "controller": 1
    });
    world["passage_rights"] = json!([{"link": "q1", "empire": 2}, {"link": "q2", "empire": 2}]);
    let withdrawn = json!({"withdraw_passage": {"link": "q1", "empire": 2}});
    let mut game = opened(&world);
    give(&mut game, &set("q1", "damaged")).unwrap();
    give(&mut game, &withdrawn).unwrap();
    end_turn(&mut game);
    let known = game.world().observe().links;
    let known: Vec<_> = known.iter().map(|link| link.id.0.as_str()).collect();
    assert_eq!(known, ["p1", "p2", "q2"]);
}

#[test]
fn a_link_names_its_controller_only_to_an_empire_that_has_met_them() {
    let mut world = fixture()["world"].clone();
    world["map"]["columns"] = json!(30);
    world["units"][0]["at"] = json!({"column": 28, "row": 2});
    let mut game = opened(&world);
    let seen = |game: &Session| {
        let links = game.world().observe().links;
        let pass = links.into_iter().find(|link| link.id.0 == "p2").unwrap();
        (pass.controller, pass.permitted)
    };
    assert_eq!(seen(&game), (None, true));
    let cut = preview(&game, "p2", LinkChange::Passage(false)).unwrap();
    assert_eq!(json!(cut[0].connection), isolated(2, &["p2"]));

    next_round(&mut game, &[withdraw()]);
    assert_eq!(seen(&game), (None, false));
    let still_cut = preview(&game, "p2", LinkChange::Passage(false)).unwrap();
    assert_eq!(still_cut, []);

    let met = opened(&fixture()["world"]);
    assert_eq!(seen(&met), (Some(ActorId(2)), true));
}

#[test]
fn the_order_of_rights_does_not_hint_at_a_hidden_one() {
    let mut world = fixture()["world"].clone();
    world["rivals"] = json!([{"actor": 2}, {"actor": 3}]);
    world["map"]["links"][0]["controller"] = json!(2);
    world["map"]["links"][2]["controller"] = json!(2);
    let shown = [json!([]), json!([{"link": "p1", "empire": 3}])].map(|hidden| {
        let mut rights = vec![json!({"link": "q1", "empire": 1})];
        rights.extend(hidden.as_array().unwrap().clone());
        world["passage_rights"] = json!(rights);
        let mut game = opened(&world);
        end_turn(&mut game);
        give(&mut game, &grant()).unwrap();
        end_turn(&mut game);
        end_turn(&mut game);
        json!(game.world().observe().passage_rights)
    });
    assert_eq!(shown[0], shown[1]);
    assert_eq!(shown[0][0]["link"], "p2");
}

#[test]
fn a_smaller_city_is_previewed_with_fewer_unhappy_citizens() {
    let mut world = fixture()["world"].clone();
    world["passage_rights"] = json!([]);
    let game = opened(&world);
    let seen = game.world().observe();
    let city = &seen.cities[1];
    assert_eq!(json!(city.connection), isolated(2, &["p2"]));
    let settler = seen
        .preview_product(game.world().rulebook(), city, "settler")
        .unwrap();
    assert_eq!(json!(settler.with.connection), isolated(1, &["p2"]));
}

#[test]
fn a_scenario_step_previews_a_link() {
    let mut scenario = fixture();
    scenario["steps"] = json!([
        {"preview_link": {"link": "p2", "change": {"passage": false}}},
        {"preview_link": {"link": "p1", "change": {"condition": "damaged"}}},
        {"preview_link": {"link": "nowhere", "change": {"passage": true}}}
    ]);
    let file = path("preview_link");
    std::fs::write(&file, scenario.to_string()).unwrap();
    let results = printed(common::run_lab(&file));
    for (index, blocked) in [(0, "p2"), (1, "p1")] {
        let cities = &results[index]["outcome"]["previewed_cities"];
        assert_eq!(cities.as_array().unwrap().len(), 1);
        assert_eq!(cities[0]["connection"], isolated(2, &[blocked]));
    }
    assert!(results[2]["outcome"].get("refused").is_some(), "{results}");
}

#[test]
fn another_empires_plan_stays_hidden_and_a_right_tells_of_the_link() {
    let mut world = fixture()["world"].clone();
    world["map"]["links"][1]["condition"] = json!("unbuilt");
    world["passage_rights"] = json!([]);
    let known = |game: &Session| -> Vec<String> {
        let links = game.world().observe().links;
        links.into_iter().map(|link| link.id.0).collect()
    };
    let mut game = opened(&world);
    assert_eq!(known(&game), ["p1", "q1", "q2"]);
    next_round(&mut game, &[grant()]);
    assert_eq!(known(&game), ["p1", "p2", "q1", "q2"]);
    assert_eq!(connection(&game), isolated(2, &["p2"]));
    end_turn(&mut game);
    assert_eq!(known(&game), ["p1", "p2"]);
}

#[test]
fn a_right_is_known_only_to_the_two_empires_it_concerns() {
    let mut world = fixture()["world"].clone();
    world["rivals"] = json!([{"actor": 2}, {"actor": 3}]);
    let mut game = opened(&world);
    let mut shown = Vec::new();
    for _ in 0..3 {
        shown.push(json!(game.world().observe().passage_rights));
        end_turn(&mut game);
    }
    let right = json!([{"link": "p2", "empire": 1}]);
    assert_eq!(shown, [right.clone(), right, json!([])]);
}

#[test]
fn rights_that_end_together_leave_no_detour_for_a_round() {
    let mut world = fixture()["world"].clone();
    world["map"]["links"][3]["condition"] = json!("complete");
    world["map"]["links"][3]["controller"] = json!(2);
    world["passage_rights"] = json!([
        {"link": "q2", "empire": 1, "until": 3},
        {"link": "p2", "empire": 1, "until": 3}
    ]);
    let mut game = opened(&world);
    let settled = [(); 2].map(|()| next_round(&mut game, &[]));
    let gold = settled.each_ref().map(|settled| settled.gold.hundredths());
    assert_eq!(gold, [400, 400]);
    assert_eq!(connection(&game), isolated(2, &["p2"]));
}

#[test]
fn passage_is_granted_only_to_empires_met_and_withdrawn_only_once() {
    let mut world = fixture()["world"].clone();
    world["rivals"] = json!([{"actor": 2}, {"actor": 3}]);
    let mut game = opened(&world);
    end_turn(&mut game);
    let mut order = grant();
    for stranger in [3, 9] {
        order["grant_passage"]["empire"] = json!(stranger);
        assert_eq!(
            give(&mut game, &order),
            Err(Refusal::NotMet(sim::ActorId(stranger)))
        );
    }
    give(&mut game, &withdraw()).unwrap();
    let none = Refusal::NoPassage {
        link: link("p2"),
        empire: sim::ActorId(1),
    };
    assert_eq!(give(&mut game, &withdraw()), Err(none));
}

#[test]
fn unlinked_cities_are_isolated_and_nothing_else_about_them_changes() {
    let expand = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/expand.json");
    let results = printed(common::run_lab(&expand));
    let last = &results.as_array().unwrap().last().unwrap()["outcome"]["observed"];
    assert_eq!(last["links"], json!([]));
    let cities = last["cities"].as_array().unwrap();
    assert_eq!(cities.len(), 3);
    assert_eq!(cities[0]["connection"], connected(0, &[]));
    for city in &cities[1..] {
        let unhappy = city["population"].as_u64().unwrap() as u32 / 3;
        assert_eq!(city["connection"], isolated(unhappy, &[]));
    }
    for city in cities {
        let mut lines = city["sources"].as_array().unwrap().iter();
        assert!(lines.all(|line| line["source"] != "connection"));
    }
}

#[test]
fn malformed_links_and_rights_name_their_field_and_a_missing_route_is_no_error() {
    let mut cases: Vec<(&str, Value)> = Vec::new();
    let mut case = |field, change: fn(&mut Value)| {
        let mut scenario = fixture();
        change(&mut scenario["world"]);
        cases.push((field, scenario));
    };
    case("world.map.links[2].id", |w| {
        w["map"]["links"][2]["id"] = json!("p1")
    });
    case("world.map.links[0].id", |w| {
        w["map"]["links"][0]["id"] = json!("")
    });
    case("world.map.links[1]: missing field `ends`", |w| {
        w["map"]["links"][1].as_object_mut().unwrap().remove("ends");
    });
    case("world.map.links[1].ends", |w| {
        w["map"]["links"][1]["ends"].as_array_mut().unwrap().pop();
    });
    case("world.map.links[1].ends", |w| {
        w["map"]["links"][1]["ends"][1] = w["map"]["links"][1]["ends"][0].clone();
    });
    case("world.map.links[1].ends[1]", |w| {
        w["map"]["links"][1]["ends"][1]["row"] = json!(5);
    });
    case("world.map.links[3].cost", |w| {
        w["map"]["links"][3]["cost"] = json!(0)
    });
    case("world.map.links[3].cost", |w| {
        w["map"]["links"][3]["cost"] = json!(-1)
    });
    case("world.map.links[3].condition", |w| {
        w["map"]["links"][3]["condition"] = json!("flooded")
    });
    case("world.map.links[1].controller", |w| {
        w["map"]["links"][1]["controller"] = json!(3)
    });
    case("world.passage_rights[0].link", |w| {
        w["passage_rights"][0]["link"] = json!("p9")
    });
    case("world.passage_rights[0].link", |w| {
        w["map"]["links"][1]
            .as_object_mut()
            .unwrap()
            .remove("controller");
    });
    case("world.passage_rights[0].empire", |w| {
        w["passage_rights"][0]["empire"] = json!(3)
    });
    case("world.passage_rights[0].empire", |w| {
        w["passage_rights"][0]["empire"] = json!(2)
    });
    case("world.passage_rights[0].until", |w| {
        w["passage_rights"][0]["until"] = json!(1)
    });
    case("world.passage_rights[1].link", |w| {
        let again = w["passage_rights"][0].clone();
        w["passage_rights"].as_array_mut().unwrap().push(again);
    });
    case("world.cities[1].owner", |w| {
        w["cities"][1]["owner"] = json!(3)
    });
    case("world.cities[1].at", |w| {
        w["cities"][1]["at"]["column"] = json!(11)
    });
    case("world.cities[1].at", |w| {
        w["cities"][1]["at"]["column"] = json!(5)
    });
    case("world.cities[1].at", |w| {
        w["map"]["tiles"].as_array_mut().unwrap().push(json!({
            "at": {"column": 8, "row": 2}, "terrain": "mountain"
        }));
    });
    case("world.cities[1].population", |w| {
        w["cities"][1]["population"] = json!(0)
    });
    case("world.cities[1].buildings[1]", |w| {
        w["cities"][1]["buildings"][1] = json!("furrows")
    });
    case("world.cities[1].buildings[1]", |w| {
        w["cities"][1]["buildings"][1] = json!("workshop")
    });
    for (index, (field, scenario)) in cases.iter().enumerate() {
        let name = format!("passage-malformed-{index}");
        assert_rejected(field, run_text(&name, &scenario.to_string()));
    }

    let mut world = fixture()["world"].clone();
    world["map"]["links"].as_array_mut().unwrap().truncate(1);
    world["passage_rights"] = json!([]);
    assert_eq!(connection(&opened(&world)), isolated(2, &[]));
}

#[test]
fn a_save_with_impossible_links_leaves_the_live_game_alone() {
    let mut game = opened(&fixture()["world"]);
    let save = path("links");
    game.save(&save).unwrap();
    let good: Value = serde_json::from_slice(&fs::read(&save).unwrap()).unwrap();
    next_round(&mut game, &[withdraw()]);
    let live = everything(&game);
    let position = "/payload/position";
    let own_right = json!([{"link": "p1", "empire": 1}]);
    let twice = json!([{"link": "p2", "empire": 1}, {"link": "p2", "empire": 1, "until": 5}]);
    for (field, value, problem) in [
        (
            "/payload/initial/map/links/1/ends/1/row".into(),
            json!(5),
            "map.links[1].ends[1]",
        ),
        (
            format!("{position}/links/conditions"),
            json!({"p1": "complete"}),
            "saved links",
        ),
        (
            format!("{position}/links/rights/0/link"),
            json!("p9"),
            "saved passage right",
        ),
        (
            format!("{position}/links/rights"),
            own_right,
            "saved passage right",
        ),
        (
            format!("{position}/links/rights"),
            twice,
            "saved passage right",
        ),
        (
            format!("{position}/actors/0/exploration/links"),
            json!({"p9": {"condition": "complete", "last_seen": 1}}),
            "saved knowledge of link \"p9\"",
        ),
        (
            format!("{position}/actors/0/exploration/links/p1/last_seen"),
            json!(2),
            "saved knowledge of link \"p1\"",
        ),
    ] {
        let mut bad = good.clone();
        *bad.pointer_mut(&field)
            .unwrap_or_else(|| panic!("no {field}")) = value;
        bad["checksum"] = json!(sim::fingerprint(&bad["payload"]));
        fs::write(&save, bad.to_string()).unwrap();
        let error = game.restore(&save, RULES).unwrap_err();
        assert!(error.contains(problem), "{field}: {error}");
        assert_eq!(everything(&game), live);
    }
}

#[test]
fn replay_names_the_order_where_a_grant_departs() {
    let mut game = opened(&fixture()["world"]);
    next_round(&mut game, &[withdraw(), grant()]);
    let save = path("grants");
    game.save(&save).unwrap();
    assert!(Session::load(&save, RULES).unwrap().replay(RULES).is_ok());
    let mut data: Value = serde_json::from_slice(&fs::read(&save).unwrap()).unwrap();
    let record = &mut data["payload"]["history"][2];
    assert_eq!(record["order"], grant());
    record["order"]["grant_passage"]["until"] = json!(9);
    data["checksum"] = json!(sim::fingerprint(&data["payload"]));
    fs::write(&save, data.to_string()).unwrap();
    let error = Session::load(&save, RULES)
        .unwrap()
        .replay(RULES)
        .unwrap_err();
    assert!(
        error.contains("order 3") && error.contains("state.links"),
        "{error}"
    );
}

#[test]
fn a_city_given_by_the_setup_is_an_ordinary_city() {
    let game = opened(&fixture()["world"]);
    let seen = game.world().observe();
    let [capital, workshop_city] = &seen.cities[..] else {
        panic!("two cities")
    };
    assert_eq!((capital.name.as_str(), capital.population), ("Memphis", 1));
    assert_eq!(workshop_city.territory.len(), 7);
    assert_eq!(workshop_city.worked_tiles.len(), 6);
    assert_eq!(workshop_city.food_surplus.hundredths(), 0);
    assert_eq!(seen.workers, 1);
    assert!(matches!(&capital.connection, Connection::Connected(route) if route.cost == 0));
    let opening = &game.notices()[0];
    assert_eq!(opening.at, capital.at);
}
