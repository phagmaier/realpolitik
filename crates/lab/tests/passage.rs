#[allow(dead_code)]
mod common;

use std::fs;
use std::path::Path;

use common::closed_pass::*;
use common::{RULES, assert_rejected, lab, printed, run_text};
use serde_json::{Value, json};
use session::{News, Session};
use sim::{
    ActorId, Blocked, CityId, CityReport, CityView, Connection, Hex, LinkChange, Refusal, Resource,
    RoadCondition, Stock, UnitKind,
};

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
fn looking_and_refused_closures_change_nothing() {
    let mut game = opened(&fixture()["world"]);
    next_round(&mut game, &[]);
    let before = everything(&game);
    let first = preview(&game, PASS, LinkChange::Passage(false)).unwrap();
    assert_eq!(
        first,
        preview(&game, PASS, LinkChange::Passage(false)).unwrap()
    );
    assert_eq!(
        game.world().preview_settlement(),
        game.world().preview_settlement()
    );
    let not_yours = Refusal::NotController(link(PASS));
    for order in [withdraw(), grant()] {
        assert_eq!(give(&mut game, &order), Err(not_yours.clone()));
        assert_eq!(everything(&game), before);
    }
    let open = next_round(&mut game, &[]);
    assert_eq!(json!(open.cities[1].connection), over_the_pass());
    assert_eq!(open.gold.hundredths(), 800);
}

#[test]
fn a_preview_shows_the_whole_city_as_the_change_then_leaves_it() {
    let mut game = opened(&fixture()["world"]);
    let closed = preview(&game, PASS, LinkChange::Passage(false)).unwrap();
    let [closed] = &closed[..] else {
        panic!("only B depends on the pass: {closed:?}")
    };
    assert_eq!(json!(closed.connection), cut_off_by(PASS));
    assert_eq!(closed.output.gold.hundredths(), 0);
    assert_eq!(closed.output.production.hundredths(), 300);
    let damaged = LinkChange::Condition(RoadCondition::Damaged);
    assert_eq!(preview(&game, BYPASS_ROUTE[0], damaged), Ok(vec![]));
    let own = preview(&game, PASS_ROUTE[0], LinkChange::Passage(false));
    assert_eq!(own, Ok(vec![]));

    end_turn(&mut game);
    assert_eq!(preview(&game, PASS, LinkChange::Passage(false)), Ok(vec![]));
    give(&mut game, &withdraw()).unwrap();
    end_turn(&mut game);
    let now = game.world().inspect_city(B).unwrap();
    assert_eq!(
        (&now.connection, now.output),
        (&closed.connection, closed.output)
    );

    let world = game.world();
    let bypass = world.observe().preview_roads(world.rulebook(), &[GAP]);
    let finished = with_road(&game, GAP, "complete");
    assert_eq!(bypass, [finished.world().inspect_city(B).unwrap()]);
    assert_eq!(json!(bypass[0].connection), over_the_bypass());

    let reopened = preview(&finished, PASS, LinkChange::Passage(true)).unwrap();
    assert_eq!(json!(reopened[0].connection), over_the_pass());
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
    let mut game = opened(&with_bypass());
    assert_eq!(connection(&game), over_the_pass());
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
    let [pass, bypass] = [over_the_pass(), over_the_bypass()];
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
    let closed = preview(&game, PASS, LinkChange::Passage(false)).unwrap();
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

    let forecast = preview(&game, PASS, LinkChange::Passage(false)).unwrap();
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
    let at = |column, row| Hex { column, row };
    let mut world = fixture()["world"].clone();
    world["rivals"] = json!([]);
    world["units"] = json!([]);
    world["passage_rights"] = json!([]);
    world["cities"].as_array_mut().unwrap().pop();
    let tiles = world["map"]["tiles"].as_array_mut().unwrap();
    tiles.retain(|tile| tile.get("road").is_none() && tile["terrain"] != "mountain");
    for (row, columns) in [(1, 2..=7), (3, 2..=7)] {
        for column in columns {
            tile_of(&mut world, at(column, row))["road"] = json!("complete");
        }
    }
    let north = connected(9, &["2,1>3,1", "3,1>2,1", "7,1>6,1"]);
    let south = connected(9, &["2,2>2,3", "3,3>2,3", "7,3>6,3"]);
    let mut check = |expected: &Value| {
        let tiles = world["map"]["tiles"].as_array().unwrap().clone();
        for turn in 0..tiles.len() {
            for reversed in [false, true] {
                let mut order = tiles.clone();
                order.rotate_left(turn);
                if reversed {
                    order.reverse();
                }
                world["map"]["tiles"] = json!(order);
                assert_eq!(connection(&opened(&world)), *expected);
            }
        }
    };
    check(&north);
    tile_of(&mut world, at(3, 0))["road"] = json!("complete");
    let game = opened(&world);
    assert_eq!(connection(&game), south);
}

#[test]
fn damage_to_either_remaining_link_isolates_and_repair_reconnects() {
    let mut game = opened(&with_bypass());
    next_round(&mut game, &[withdraw()]);
    let [own, unowned] = [(1, 3), (3, 4)].map(|(column, row)| Hex { column, row });
    for remaining in [own, unowned] {
        assert_eq!(connection(&game), over_the_bypass());
        let mut damaged = with_road(&game, remaining, "damaged");
        assert_eq!(connection(&damaged), cut_off_by(PASS));
        let gold = damaged.world().observe().gold;
        assert_eq!(next_round(&mut damaged, &[]).gold, gold);
        game = with_road(&damaged, remaining, "complete");
    }
    assert_eq!(connection(&game), over_the_bypass());

    let near_a = Hex { column: 3, row: 2 };
    let game = with_road(&with_road(&game, near_a, "damaged"), own, "damaged");
    assert_eq!(connection(&game), cut_off_by(BYPASS_ROUTE[0]));
}

#[test]
fn a_grant_that_ends_isolates_without_an_order_and_the_forecast_says_so() {
    let mut world = fixture()["world"].clone();
    world["passage_rights"][0]["until"] = json!(3);
    let mut game = opened(&world);
    let first = next_round(&mut game, &[]);
    assert_eq!(json!(first.cities[1].connection), over_the_pass());
    let forecast = game.world().preview_settlement();
    let second = next_round(&mut game, &[]);
    assert_eq!(second, forecast);
    assert_eq!(json!(second.cities[1].connection), cut_off_by(PASS));
    assert_eq!(
        (first.gold.hundredths(), second.gold.hundredths()),
        (400, 400)
    );
    assert_eq!(json!(game.world().observe().passage_rights), json!([]));

    end_turn(&mut game);
    let until = |round: u32| json!({"grant_passage": {"link": PASS, "empire": 1, "until": round}});
    assert_eq!(give(&mut game, &until(3)), Err(Refusal::RoundBegan(3)));
    let open = over_the_pass();
    give(&mut game, &until(4)).unwrap();
    give(&mut game, &until(5)).unwrap();
    end_turn(&mut game);
    assert_eq!(connection(&game), open);
    next_round(&mut game, &[until(9), until(6)]);
    assert_eq!(connection(&game), open);
    next_round(&mut game, &[]);
    assert_eq!(connection(&game), cut_off_by(PASS));
}

#[test]
fn every_third_citizen_pays_while_connected_and_is_unhappy_while_not() {
    for (population, gold, unhappy) in [(1, 2, 0), (2, 2, 0), (3, 3, 1), (5, 3, 1), (7, 4, 2)] {
        let mut world = fixture()["world"].clone();
        world["cities"][1]["population"] = json!(population);
        let game = opened(&world);
        let city = game.world().inspect_city(B).unwrap();
        assert_eq!(city.output.gold.hundredths(), gold * 100);
        let cut = preview(&game, PASS, LinkChange::Passage(false)).unwrap();
        assert_eq!(json!(cut[0].connection), isolated(unhappy, &[PASS]));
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
    assert_eq!(observed["passage_rights"], json!([]));
    assert_eq!(observed["cities"][1]["connection"], over_the_bypass());
    assert_eq!(
        printed(lab().arg("replay").arg(&save).output().unwrap()),
        observed
    );
}

fn network_news(game: &Session) -> Vec<(u32, Hex, News)> {
    let notices = game.notices().iter();
    let news = notices.filter(|it| matches!(it.kind, News::CutOff { .. } | News::Connected(_)));
    news.map(|it| (it.round, it.at, it.kind.clone())).collect()
}

#[test]
fn the_log_says_when_a_city_is_cut_off_and_when_it_is_connected_again() {
    let at = Hex { column: 8, row: 2 };
    let cut = |round, closed_by| (round, at, News::CutOff { city: B, closed_by });
    let joined = |round| (round, at, News::Connected(B));
    let pave = json!({"improve": {"worker": 2, "improvement": "road"}});
    for (orders, expected) in [
        (vec![], vec![cut(3, Some(RIVAL)), joined(5)]),
        (vec![pave], vec![cut(3, Some(RIVAL)), joined(3)]),
    ] {
        let mut game = opened(&fixture()["world"]);
        for order in orders {
            give(&mut game, &order).unwrap();
        }
        for rival_orders in [vec![], vec![withdraw()], vec![], vec![grant()], vec![]] {
            next_round(&mut game, &rival_orders);
            let save = path("network-news");
            game.save(&save).unwrap();
            game = Session::load(&save, RULES).unwrap();
        }
        assert_eq!(network_news(&game), expected);
        game.replay(RULES).unwrap();
    }
}

#[test]
fn the_log_names_whoever_closed_the_road_in_use_not_another_that_is_shut() {
    let hex = |column, row| Hex { column, row };
    let straight = [3, 4, 5, 6, 7].map(|column| hex(column, 4));
    let north = [(2, 3), (3, 2), (4, 2), (5, 2), (6, 2), (7, 2), (7, 3)];
    let north = north.map(|(column, row)| hex(column, row));
    for shut in ["by another empire", "by damage"] {
        let mut world = json!({
            "map": {"columns": 11, "rows": 9, "tiles": []},
            "city_center": {}, "buildings": [], "sources": [],
            "settler": {"id": 1, "at": hex(2, 4)},
            "cities": [
                {"owner": 1, "at": hex(2, 4)},
                {"owner": 1, "at": hex(8, 4), "population": 6},
                {"owner": 2, "at": hex(5, 0), "land": [hex(5, 2)]},
                {"owner": 3, "at": hex(5, 6), "land": []}
            ],
            "rivals": [{"actor": 2}, {"actor": 3}],
            "units": [
                {"owner": 2, "id": 1, "kind": "warrior", "at": hex(5, 1)},
                {"owner": 3, "id": 1, "kind": "warrior", "at": hex(5, 7)}
            ],
            "passage_rights": [{"link": PASS, "empire": 1}]
        });
        for at in straight.into_iter().chain(north) {
            tile_of(&mut world, at)["road"] = json!("complete");
        }
        if shut == "by damage" {
            tile_of(&mut world, straight[2])["road"] = json!("damaged");
        } else {
            world["cities"][3]["land"] = json!([straight[2]]);
        }
        let mut game = opened(&world);
        end_turn(&mut game);
        give(&mut game, &withdraw()).unwrap();
        end_turn(&mut game);
        end_turn(&mut game);
        let closed_by = Some(RIVAL);
        let cut = News::CutOff { city: B, closed_by };
        assert_eq!(network_news(&game), [(2, hex(8, 4), cut)], "{shut}");
        game.replay(RULES).unwrap();
    }
}

#[test]
fn a_road_found_on_a_walk_joins_its_city_at_once_and_a_first_look_is_no_news() {
    let mut game = opened(&hidden_road(Hex { column: 6, row: 7 }));
    assert_eq!(network_news(&game), []);
    give(&mut game, &walk([6, 5, 4])).unwrap();
    let at = game.world().inspect_city(B).unwrap().at;
    assert_eq!(network_news(&game), [(1, at, News::Connected(B))]);
    assert_eq!(network_news(&opened(&fixture()["world"])), []);
}

#[test]
fn a_used_road_gives_notice_of_damage_but_an_unseen_repair_does_not() {
    let mut game = opened(&hidden_road(LOOKOUT));
    give(&mut game, &walk([5, 6, 7])).unwrap();
    let open = connected(10, &HIDDEN_ROUTE);
    assert_eq!(connection(&game), open);
    assert_eq!(json!(next_round(&mut game, &[]).cities[1].connection), open);

    let cut = with_road(&game, HIDDEN, "damaged");
    let middle = HIDDEN_ROUTE[1];
    assert_eq!(connection(&cut), cut_off_by(middle));
    let mut game = with_road(&cut, HIDDEN, "complete");
    assert_eq!(connection(&game), cut_off_by(middle));
    next_round(&mut game, &[]);
    assert_eq!(connection(&game), cut_off_by(middle));
    let hoped = preview(
        &game,
        middle,
        LinkChange::Condition(RoadCondition::Complete),
    )
    .unwrap();
    assert_eq!(json!(hoped[0].connection), open);

    let save = path("remembered");
    game.save(&save).unwrap();
    let loaded = Session::load(&save, RULES).unwrap();
    assert_eq!(everything(&loaded), everything(&game));

    give(&mut game, &walk([6, 5, 4])).unwrap();
    assert_eq!(connection(&game), open);
}

#[test]
fn a_route_that_relies_on_an_old_report_is_marked_uncertain() {
    let near_a = Hex { column: 3, row: 2 };
    let mut world = hidden_road(LOOKOUT);
    tile_of(&mut world, near_a)["road"] = json!("damaged");
    let mut game = opened(&world);
    let repaired = LinkChange::Condition(RoadCondition::Complete);
    let open = connected(10, &HIDDEN_ROUTE);
    let seen_now = preview(&game, HIDDEN_ROUTE[0], repaired).unwrap();
    assert_eq!(json!(seen_now[0].connection), open);

    give(&mut game, &walk([5, 6, 7])).unwrap();
    let game = with_road(&game, HIDDEN, "damaged");
    let mut remembered = open;
    remembered["connected"]["uncertain"] = json!(true);
    let hoped = preview(&game, HIDDEN_ROUTE[0], repaired).unwrap();
    assert_eq!(json!(hoped[0].connection), remembered);
    let game = with_road(&game, near_a, "complete");
    assert_eq!(connection(&game), cut_off_by(HIDDEN_ROUTE[1]));
}

fn known(game: &Session) -> Vec<String> {
    let links = game.world().observe().links;
    links
        .iter()
        .map(|known| known.link.id.to_string())
        .collect()
}

#[test]
fn a_right_taken_back_before_the_holders_first_turn_tells_it_nothing() {
    let near_a = PASS_ROUTE[0];
    let mut world = fixture()["world"].clone();
    world["passage_rights"] = json!([{"link": near_a, "empire": 2}]);
    let withdrawn = json!({"withdraw_passage": {"link": near_a, "empire": 2}});
    for (orders, shown) in [(vec![], true), (vec![withdrawn], false)] {
        let mut game = opened(&world);
        for order in orders {
            give(&mut game, &order).unwrap();
        }
        end_turn(&mut game);
        assert_eq!(known(&game).iter().any(|id| id == near_a), shown);
        let seen = game.world().observe();
        let capital = seen.map.tiles.get(&Hex { column: 2, row: 2 });
        assert_eq!(capital.is_some(), shown);
    }
}

#[test]
fn a_right_shows_the_road_it_covers_and_whose_it_is() {
    let pass = "6,2>5,2";
    let mut world = with_the_pass_out_of_sight();
    let controller = |game: &Session| {
        let links = game.world().observe().links;
        let pass = links.iter().find(|known| known.link.id == link(pass));
        pass.map(|known| (known.link.controller, known.permitted))
    };
    let untold = opened(&world);
    assert_eq!(controller(&untold), None);
    assert_eq!(connection(&untold), isolated(2, &[]));
    assert!(!untold.world().observe().map.tiles.contains_key(&HIDDEN));

    world["passage_rights"] = json!([{"link": pass, "empire": 1}]);
    let mut game = opened(&world);
    assert_eq!(controller(&game), Some((Some(RIVAL), true)));
    let route = ["2,2>3,2", "4,2>3,2", pass, "7,2>6,2", "9,2>8,2"];
    assert_eq!(connection(&game), connected(12, &route));
    let withdrawn = json!({"withdraw_passage": {"link": pass, "empire": 1}});
    next_round(&mut game, &[withdrawn]);
    assert_eq!(controller(&game), Some((Some(RIVAL), false)));
    assert_eq!(connection(&game), cut_off_by(pass));
}

#[test]
fn the_order_of_rights_does_not_hint_at_a_hidden_one() {
    let mut world = fixture()["world"].clone();
    world["rivals"] = json!([{"actor": 2}, {"actor": 3}]);
    world["units"] = json!([]);
    let cities = world["cities"].as_array_mut().unwrap();
    cities.push(json!({"owner": 2, "at": GAP}));
    let later = "5,4>6,4";
    let shown = [json!([]), json!([{"link": PASS, "empire": 3}])].map(|hidden| {
        let mut rights = vec![json!({"link": later, "empire": 1})];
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
    assert_eq!(shown[0][0]["link"], PASS);
    assert_eq!(shown[0][1]["link"], later);
}

#[test]
fn a_smaller_city_is_previewed_with_fewer_unhappy_citizens() {
    let mut world = fixture()["world"].clone();
    world["passage_rights"] = json!([]);
    let game = opened(&world);
    let seen = game.world().observe();
    let city = &seen.cities[1];
    assert_eq!(json!(city.connection), cut_off_by(PASS));
    let settler = seen
        .preview_product(game.world().rulebook(), city, "settler")
        .unwrap();
    assert_eq!(json!(settler.with.connection), isolated(1, &[PASS]));
}

#[test]
fn a_scenario_step_previews_a_link() {
    let mut scenario = fixture();
    scenario["steps"] = json!([
        {"preview_link": {"link": PASS, "change": {"passage": false}}},
        {"preview_link": {"link": PASS_ROUTE[0], "change": {"condition": "damaged"}}},
        {"preview_link": {"link": "0,0>1,0", "change": {"passage": true}}}
    ]);
    let file = path("preview_link");
    std::fs::write(&file, scenario.to_string()).unwrap();
    let results = printed(common::run_lab(&file));
    for (index, blocked) in [(0, PASS), (1, PASS_ROUTE[0])] {
        let cities = &results[index]["outcome"]["previewed_cities"];
        assert_eq!(cities.as_array().unwrap().len(), 1);
        assert_eq!(cities[0]["connection"], cut_off_by(blocked));
    }
    assert!(results[2]["outcome"].get("refused").is_some(), "{results}");
}

#[test]
fn a_right_is_known_only_to_the_two_empires_it_concerns() {
    let mut world = fixture()["world"].clone();
    world["rivals"] = json!([{"actor": 2}, {"actor": 3}]);
    let right = |empire: u32| json!({"link": PASS, "empire": empire});
    for (setup, shown) in [
        (vec![1], [vec![1], vec![1], vec![]]),
        (vec![3, 1], [vec![1], vec![1, 3], vec![3]]),
    ] {
        world["passage_rights"] = setup.into_iter().map(right).collect();
        let mut game = opened(&world);
        for empires in shown {
            let expected: Value = empires.into_iter().map(right).collect();
            assert_eq!(json!(game.world().observe().passage_rights), expected);
            end_turn(&mut game);
        }
    }
}

#[test]
fn rights_that_end_together_leave_no_detour_for_a_round() {
    let mut world = fixture()["world"].clone();
    world["units"] = json!([]);
    let cities = world["cities"].as_array_mut().unwrap();
    cities.push(json!({"owner": 2, "at": GAP}));
    let until = |link: &str, round: u32| json!({"link": link, "empire": 1, "until": round});
    let detour = |round| [until("4,4>3,4", round), until("5,4>6,4", round)];
    for (end, second) in [(3, cut_off_by(PASS)), (9, json!(null))] {
        let mut rights = vec![until(PASS, 3)];
        rights.extend(detour(end));
        world["passage_rights"] = json!(rights);
        let mut game = opened(&world);
        assert_eq!(connection(&game), over_the_pass());
        let settled = [(); 2].map(|()| next_round(&mut game, &[]));
        let gold = settled.each_ref().map(|settled| settled.gold.hundredths());
        if second.is_null() {
            assert_eq!(gold, [400, 800]);
        } else {
            assert_eq!(gold, [400, 400]);
            assert_eq!(connection(&game), second);
        }
    }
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
            Err(Refusal::NotMet(ActorId(stranger)))
        );
    }
    give(&mut game, &withdraw()).unwrap();
    let none = Refusal::NoPassage {
        link: link(PASS),
        empire: ActorId(1),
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
    case("world.map.tiles[7].road", |w| {
        assert_eq!(w["map"]["tiles"][7]["terrain"], "mountain");
        w["map"]["tiles"][7]["road"] = json!("complete")
    });
    case("world.map.tiles[11].road", |w| {
        w["map"]["tiles"][11]["road"] = json!("flooded")
    });
    case("world.map.links: unknown field `links`", |w| {
        w["map"]["links"] = json!([])
    });
    case("world.passage_rights[0].link", |w| {
        w["passage_rights"][0]["link"] = json!("p2")
    });
    case("world.passage_rights[0].link", |w| {
        w["passage_rights"][0]["link"] = json!("5,4>4,4")
    });
    case("world.passage_rights[0].link", |w| {
        w["passage_rights"][0]["link"] = json!("4,2>3,2")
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
    case("world.cities[2].land[0]", |w| {
        w["cities"][2]["land"][0]["row"] = json!(1)
    });
    case("world.cities[2].land[0]", |w| {
        w["cities"][2]["land"][0]["row"] = json!(4)
    });
    case("world.cities[2].land[0]", |w| {
        w["cities"][2]["land"][0] = json!({"column": 3, "row": 2})
    });
    case("world.cities[2].land[1]", |w| {
        let again = w["cities"][2]["land"][0].clone();
        w["cities"][2]["land"].as_array_mut().unwrap().push(again);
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
    for tile in world["map"]["tiles"].as_array_mut().unwrap() {
        tile.as_object_mut().unwrap().remove("road");
    }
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
    let roads = &good["payload"]["position"]["roads"];
    let with = |road: Value| {
        let mut roads = roads.as_array().unwrap().clone();
        roads.push(road);
        json!(roads)
    };
    let hex = |column: u16, row: u16| json!({"column": column, "row": row});
    let road = |at: Value| json!({"at": at, "condition": "complete"});
    let mut no_center = roads.as_array().unwrap().clone();
    no_center.retain(|road| road["at"] != hex(8, 2));
    let right =
        |from: Value, to: Value, empire: u32| json!([{"from": from, "to": to, "empire": empire}]);
    let twice = json!([
        {"from": hex(5, 2), "to": hex(4, 2), "empire": 1},
        {"from": hex(5, 2), "to": hex(4, 2), "empire": 1, "until": 5}
    ]);
    let mut unpaved = roads.as_array().unwrap().clone();
    unpaved.retain(|road| road["at"] != hex(3, 2));
    let memory = format!("{position}/actors/1/exploration/view/tiles");
    let remembered = good.pointer(&memory).unwrap().as_array().unwrap();
    let recalled = |change: Value| {
        let mut tiles = remembered.clone();
        let mut last = tiles.pop().unwrap();
        for (field, value) in change.as_object().unwrap() {
            *last.pointer_mut(field).unwrap() = value.clone();
        }
        tiles.push(last);
        json!(tiles)
    };
    let mut paved = remembered.last().unwrap().clone();
    assert!(paved["tile"].get("road").is_none());
    paved["tile"]["road"] = json!("complete");
    let with_memory = |seen: Value| {
        let mut tiles = remembered.clone();
        tiles.push(seen);
        json!(tiles)
    };
    let rights = format!("{position}/passage_rights");
    let saved_roads = format!("{position}/roads");
    for (field, value, problem) in [
        (
            "/payload/initial/map/tiles/11/terrain".into(),
            json!("mountain"),
            "map.tiles[11].road",
        ),
        (saved_roads.clone(), with(road(hex(11, 2))), "saved road at"),
        (saved_roads.clone(), with(road(hex(4, 1))), "saved road at"),
        (saved_roads.clone(), with(road(hex(3, 2))), "saved road at"),
        (saved_roads.clone(), json!(unpaved), "saved road at"),
        (saved_roads, json!(no_center), "saved city"),
        (
            format!("{position}/improvements"),
            json!([{"at": hex(1, 1), "improvement": "road"}]),
            "saved improvement",
        ),
        (memory.clone(), with_memory(paved), "is listed twice"),
        (
            memory.clone(),
            recalled(json!({"/tile": {"at": hex(1, 1), "road": "complete"}})),
            "saved memory of",
        ),
        (
            memory.clone(),
            recalled(json!({"/tile/at": hex(60, 60)})),
            "saved memory of",
        ),
        (
            memory.clone(),
            recalled(json!({"/last_seen": 2})),
            "saved memory of",
        ),
        (
            memory,
            recalled(json!({"/last_seen": 0})),
            "saved memory of",
        ),
        (
            rights.clone(),
            right(hex(5, 2), hex(7, 2), 1),
            "saved passage right",
        ),
        (
            rights.clone(),
            right(hex(5, 1), hex(5, 2), 1),
            "saved passage right",
        ),
        (
            rights.clone(),
            right(hex(3, 2), hex(4, 2), 1),
            "saved passage right",
        ),
        (
            rights.clone(),
            right(hex(5, 2), hex(4, 2), 9),
            "saved passage right",
        ),
        (rights, twice, "is listed twice"),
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
        error.contains("order 3") && error.contains("state.passage_rights"),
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
    assert_eq!(seen.workers, 2);
    assert!(matches!(&capital.connection, Connection::Connected(route) if route.cost == 0));
    let opening = &game.notices()[0];
    assert_eq!(opening.at, capital.at);
}
