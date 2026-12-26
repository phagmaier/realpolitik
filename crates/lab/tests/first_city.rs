mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use common::{assert_rejected, parse_results, refusal, results, run_lab, run_text};
use serde_json::{Value, json};

const RIVER: (u16, u16) = (2, 1);
const HILL: (u16, u16) = (3, 2);
const BARREN: (u16, u16) = (1, 2);
const OTHER_BARREN: (u16, u16) = (1, 1);

fn fixture_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/first-city.json")
}

fn fixture() -> Value {
    serde_json::from_str(&fs::read_to_string(fixture_path()).unwrap()).unwrap()
}

fn fixture_with_steps(steps: Vec<Value>) -> Value {
    let mut scenario = fixture();
    scenario["steps"] = Value::Array(steps);
    scenario
}

fn settlements(results: &[Value]) -> Vec<Value> {
    results
        .iter()
        .filter_map(|result| result["outcome"]["accepted"].as_array())
        .flatten()
        .filter_map(|event| event.get("settled").cloned())
        .collect()
}

fn found() -> Value {
    json!({ "order": { "found_city": { "settler": 1 } } })
}

fn queue(items: &[&str]) -> Value {
    json!({ "order": { "set_production": { "city": 1, "queue": items } } })
}

fn lock((column, row): (u16, u16)) -> Value {
    json!({ "order": { "lock_citizen": { "city": 1, "tile": { "column": column, "row": row } } } })
}

fn release((column, row): (u16, u16)) -> Value {
    json!({ "order": { "release_citizen": { "city": 1, "tile": { "column": column, "row": row } } } })
}

fn previewed(step: &Value) -> Value {
    let (name, order) = step["order"].as_object().unwrap().iter().next().unwrap();
    let preview = match name.as_str() {
        "lock_citizen" => "preview_lock",
        "release_citizen" => "preview_release",
        other => panic!("{other} has no city preview"),
    };
    json!({ preview: order })
}

fn hexes(tiles: &[(u16, u16)]) -> Value {
    let hex = |&(column, row): &(u16, u16)| json!({ "column": column, "row": row });
    tiles.iter().map(hex).collect()
}

fn end_turn() -> Value {
    json!({ "order": "end_turn" })
}

fn inspect() -> Value {
    json!({ "inspect": { "city": 1 } })
}

fn preview() -> Value {
    json!("preview_settlement")
}

fn food_and_population(settlement: &Value) -> (i64, i64, i64) {
    let city = &settlement["cities"][0];
    (
        city["food_surplus"].as_i64().unwrap(),
        city["food_stored"].as_i64().unwrap(),
        city["population"].as_i64().unwrap(),
    )
}

#[test]
fn seven_settlements_match_the_table() {
    let settlements = settlements(&parse_results(run_lab(&fixture_path())));
    let rows: Vec<[i64; 7]> = settlements
        .iter()
        .map(|settlement| {
            let city = &settlement["cities"][0];
            [
                &city["food_surplus"],
                &city["food_stored"],
                &city["population"],
                &city["production_added"],
                &city["production_stored"],
                &settlement["gold_added"],
                &settlement["gold"],
            ]
            .map(|value| value.as_i64().unwrap())
        })
        .collect();

    assert_eq!(
        rows,
        [
            [4, 4, 1, 2, 2, 1, 1],
            [4, 8, 1, 2, 4, 1, 2],
            [4, 0, 2, 2, 6, 1, 3],
            [2, 2, 2, 4, 10, 1, 4],
            [2, 4, 2, 4, 14, 1, 5],
            [2, 6, 2, 4, 2, 1, 6],
            [4, 10, 2, 4, 6, 1, 7],
        ]
    );

    let completed: Vec<&Value> = settlements
        .iter()
        .map(|settlement| &settlement["cities"][0]["completed"])
        .collect();
    assert_eq!(completed[..5], [&Value::Null; 5]);
    assert_eq!(completed[5], "storehouse");
    assert_eq!(completed[6], &Value::Null);
}

#[test]
fn explain_shows_the_final_city_ledger_or_refuses_an_unknown_city() {
    let explain = |id: &str| {
        Command::new(env!("CARGO_BIN_EXE_lab"))
            .arg("explain")
            .arg(fixture_path())
            .args(["--city", id])
            .output()
            .unwrap()
    };
    let output = explain("1");
    assert!(output.status.success());
    let ledger: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        ledger["total"],
        json!({"food":8,"production":4,"gold":1,"science":0,"culture":0})
    );
    assert!(
        ledger["lines"]
            .as_array()
            .unwrap()
            .contains(&json!({"source":"storehouse", "resource":"food", "amount":{"flat":2}}))
    );
    let missing = explain("2");
    assert_rejected("there is no city 2", missing);
}

#[test]
fn looking_never_settles() {
    let undisturbed = settlements(&results("undisturbed", &fixture()));
    assert_eq!(undisturbed.len(), 7);

    let mut steps = Vec::new();
    for step in fixture()["steps"].as_array().unwrap() {
        steps.push(step.clone());
        steps.extend([inspect(), preview(), inspect(), preview()]);
    }
    let watched = results("watched", &fixture_with_steps(steps));

    assert_eq!(settlements(&watched), undisturbed);
    for looks in watched.chunks(5) {
        assert_eq!(looks[1]["outcome"], looks[3]["outcome"]);
        assert_eq!(looks[2]["outcome"], looks[4]["outcome"]);
        assert!(looks[1]["outcome"]["inspected"].is_object());
    }
    let predicted: Vec<&Value> = watched
        .chunks(5)
        .zip(watched.chunks(5).skip(1))
        .filter(|(_, next)| next[0]["step"]["order"] == "end_turn")
        .map(|(looks, _)| &looks[2]["outcome"]["previewed"])
        .collect();
    assert_eq!(predicted, undisturbed.iter().collect::<Vec<_>>());
}

#[test]
fn an_empty_queue_loses_production_and_is_reported() {
    let results = results(
        "empty-queue",
        &fixture_with_steps(vec![
            found(),
            queue(&["storehouse"]),
            end_turn(),
            queue(&[]),
            end_turn(),
            queue(&["storehouse"]),
            end_turn(),
        ]),
    );
    let settlements = settlements(&results);
    let production: Vec<[&Value; 3]> = settlements
        .iter()
        .map(|settlement| {
            let city = &settlement["cities"][0];
            [
                &city["production_added"],
                &city["production_lost"],
                &city["production_stored"],
            ]
        })
        .collect();
    assert_eq!(json!(production), json!([[2, 0, 2], [0, 2, 0], [2, 0, 4]]));
    assert_eq!(settlements[1]["gold"], 2);

    let unresolved =
        |index: usize| &results[index]["outcome"]["accepted"][0]["turn_ended"]["unresolved"];
    assert_eq!(unresolved(2), &json!([]));
    assert_eq!(unresolved(4), &json!([{ "empty_queue": { "city": 1 } }]));
}

#[test]
fn a_settler_left_waiting_is_reported() {
    let results = results("idle-settler", &fixture_with_steps(vec![end_turn()]));
    assert_eq!(
        results[0]["outcome"]["accepted"][0]["turn_ended"]["unresolved"],
        json!([{ "idle_settler": { "settler": 1 } }])
    );
}

#[test]
fn locking_the_hill_moves_the_only_citizen() {
    let results = results(
        "hill",
        &fixture_with_steps(vec![
            found(),
            queue(&["storehouse"]),
            lock(HILL),
            end_turn(),
            lock(RIVER),
            end_turn(),
        ]),
    );
    let settlements = settlements(&results);
    let on_hill = &settlements[0]["cities"][0];
    assert_eq!(on_hill["food_surplus"], 1);
    assert_eq!(on_hill["production_added"], 4);
    let on_river = &settlements[1]["cities"][0];
    assert_eq!(on_river["food_surplus"], 4);
    assert_eq!(on_river["production_added"], 2);
}

#[test]
fn every_figure_shown_before_a_citizen_moves_comes_true() {
    let moves = [
        (lock(HILL), [HILL], &[HILL][..], [1, 4]),
        (release(HILL), [RIVER], &[], [4, 2]),
        (lock(RIVER), [RIVER], &[RIVER], [4, 2]),
        (release(RIVER), [RIVER], &[], [4, 2]),
    ];
    for (index, (order, worked, locked, figures)) in moves.iter().enumerate() {
        let mut steps = vec![found(), queue(&["storehouse"])];
        steps.extend(moves[..index].iter().map(|(order, ..)| order.clone()));
        let at = steps.len();
        steps.extend([inspect(), previewed(order), inspect(), order.clone()]);
        steps.extend([inspect(), end_turn()]);
        let results = results(&format!("citizen-{index}"), &fixture_with_steps(steps));
        let inspected = |step: usize| &results[step]["outcome"]["inspected"];

        let shown = &results[at + 1]["outcome"]["previewed_city"];
        assert_eq!(shown["worked_tiles"], hexes(worked), "{order}");
        assert_eq!(shown["locked_tiles"], hexes(locked), "{order}");
        let shown_figures = [&shown["food_surplus"], &shown["output"]["production"]];
        assert_eq!(
            shown_figures,
            figures.map(Value::from).each_ref(),
            "{order}"
        );

        assert_eq!(inspected(at), inspected(at + 2), "looking moved a citizen");
        assert_eq!(shown, inspected(at + 4), "{order}");
        let settlement = &settlements(&results)[0]["cities"][0];
        assert_eq!(settlement["ledger"]["total"], shown["output"], "{order}");
        assert_eq!(settlement["ledger"]["lines"], shown["sources"], "{order}");
        assert_eq!(settlement["food_surplus"], shown["food_surplus"]);
    }
}

#[test]
fn a_released_citizen_stays_released_after_a_save_and_a_replay() {
    let file = |name: &str| Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let lab = |args: &[&Path]| {
        let output = Command::new(env!("CARGO_BIN_EXE_lab")).args(args).output();
        let output = output.unwrap();
        let problem = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{problem}");
        serde_json::from_slice::<Value>(&output.stdout).unwrap()
    };
    let scenario = file("released.json");
    let steps = vec![
        found(),
        queue(&["storehouse"]),
        lock(HILL),
        end_turn(),
        release(HILL),
        end_turn(),
        inspect(),
    ];
    fs::write(&scenario, fixture_with_steps(steps).to_string()).unwrap();
    let [run, replay, resume] = ["run", "replay", "resume"].map(Path::new);
    let whole = lab(&[run, &scenario]);
    let save = file("released-save.json");
    lab(&[run, &scenario, Path::new("--save"), &save]);

    let resumed = lab(&[resume, &save]);
    assert_eq!(resumed["cities"][0], whole[6]["outcome"]["inspected"]);
    assert_eq!(resumed["cities"][0]["worked_tiles"], hexes(&[RIVER]));
    assert_eq!(resumed["cities"][0]["locked_tiles"], hexes(&[]));
    assert_eq!(resumed["cities"][0]["food_stored"], 1 + 4);
    assert_eq!(lab(&[replay, &save, &scenario]), resumed);
}

#[test]
fn only_a_locked_tile_can_be_released() {
    let steps = vec![
        found(),
        lock(HILL),
        inspect(),
        release(RIVER),
        previewed(&release(RIVER)),
        release((2, 2)),
        release((7, 2)),
        inspect(),
        release(HILL),
        release(HILL),
    ];
    let results = results("not-locked", &fixture_with_steps(steps));
    for step in [3, 4] {
        let reason = "column 2, row 1 is not locked";
        assert_eq!(refusal(&results[step]), reason);
    }
    assert_eq!(refusal(&results[5]), "column 2, row 2 is not locked");
    assert_eq!(refusal(&results[6]), "column 7, row 2 is not locked");
    assert_eq!(results[2]["outcome"], results[7]["outcome"]);
    assert_eq!(refusal(&results[9]), "column 3, row 2 is not locked");
}

#[test]
fn starvation_spares_the_last_citizen() {
    let mut scenario = fixture_with_steps(vec![found(), end_turn(), end_turn()]);
    scenario["world"]["map"]["tiles"][0]["yields"]["food"] = json!(0);
    scenario["world"]["city_center"]["food"] = json!(0);
    let settlements = settlements(&results("starvation", &scenario));
    assert_eq!(
        settlements
            .iter()
            .map(food_and_population)
            .collect::<Vec<_>>(),
        [(-2, 0, 1), (-2, 0, 1)]
    );
}

#[test]
fn a_shortage_drains_the_store_before_it_costs_a_citizen() {
    let settlements = settlements(&results(
        "shortage",
        &fixture_with_steps(vec![
            found(),
            end_turn(),
            end_turn(),
            end_turn(),
            end_turn(),
            lock(BARREN),
            lock(OTHER_BARREN),
            end_turn(),
            end_turn(),
            end_turn(),
            end_turn(),
        ]),
    ));
    assert_eq!(
        settlements[3..]
            .iter()
            .map(food_and_population)
            .collect::<Vec<_>>(),
        [(2, 2, 2), (-1, 1, 2), (-1, 0, 2), (-1, 0, 1), (1, 1, 1)]
    );
}

#[test]
fn switching_production_keeps_progress() {
    let scenario = fixture_with_steps(vec![
        found(),
        queue(&["storehouse"]),
        end_turn(),
        queue(&["workshop", "storehouse"]),
        end_turn(),
        queue(&["storehouse", "workshop"]),
        end_turn(),
    ]);
    let stored: Vec<Value> = settlements(&results("switching", &scenario))
        .iter()
        .map(|settlement| settlement["cities"][0]["production_stored"].clone())
        .collect();
    assert_eq!(stored, [2, 2, 4]);
}

#[test]
fn refused_orders_explain_themselves_and_change_nothing() {
    let (distance_three_on_odd_row, distance_four_on_odd_row) = ((4, 1), (5, 1));
    let (distance_three_on_even_row, distance_four_on_even_row) = ((5, 2), (6, 2));
    let buy =
        |column, row| json!({"order":{"buy_tile":{"city":1,"tile":{"column":column,"row":row}}}});
    let mut scenario = fixture_with_steps(vec![
        inspect(),
        queue(&["storehouse"]),
        json!({ "order": { "found_city": { "settler": 9 } } }),
        found(),
        inspect(),
        found(),
        queue(&["palace"]),
        queue(&["storehouse", "storehouse"]),
        lock((2, 2)),
        lock((7, 2)),
        lock(distance_four_on_odd_row),
        lock(distance_four_on_even_row),
        inspect(),
        end_turn(),
        buy(4, 2),
        buy(4, 1),
        buy(5, 2),
        lock(distance_three_on_odd_row),
        lock(distance_three_on_even_row),
        lock(distance_three_on_even_row),
    ]);
    scenario["world"]["city_center"]["gold"] = json!(60);
    let mut results = results("refusals", &scenario).into_iter();
    let mut next = || results.next().unwrap();

    assert_eq!(refusal(&next()), "there is no city 1");
    assert_eq!(refusal(&next()), "there is no city 1");
    assert_eq!(refusal(&next()), "there is no settler 9");
    assert!(next()["outcome"]["accepted"].is_array());
    let before = next();
    assert_eq!(refusal(&next()), "there is no settler 1");
    assert_eq!(refusal(&next()), "there is no building \"palace\"");
    assert_eq!(refusal(&next()), "\"storehouse\" is queued twice");
    assert_eq!(refusal(&next()), "the city center is always worked");
    assert_eq!(refusal(&next()), "column 7, row 2 is off the map");
    let too_far = "is 4 hexes from the city; citizens work within 3";
    assert_eq!(refusal(&next()), format!("column 5, row 1 {too_far}"));
    assert_eq!(refusal(&next()), format!("column 6, row 2 {too_far}"));
    assert_eq!(next()["outcome"], before["outcome"]);
    for _ in 0..6 {
        assert!(next()["outcome"]["accepted"].is_array());
    }
    assert_eq!(refusal(&next()), "column 5, row 2 is already locked");
}

#[test]
fn a_finished_building_cannot_be_queued_again() {
    let mut steps = fixture()["steps"].as_array().unwrap().clone();
    steps.push(queue(&["storehouse"]));
    let results = results("rebuilt", &fixture_with_steps(steps));
    assert_eq!(
        refusal(results.last().unwrap()),
        "the city already has \"storehouse\""
    );
}

#[test]
fn malformed_scenarios_fail_before_any_result() {
    let mut cases: Vec<(&str, Value)> = Vec::new();
    let mut case = |field, change: fn(&mut Value)| {
        let mut scenario = fixture();
        change(&mut scenario);
        cases.push((field, scenario));
    };

    case("missing field `steps`", |s| {
        s.as_object_mut().unwrap().remove("steps");
    });
    case("wrld", |s| s["wrld"] = json!({}));
    case("world: missing field `settler`", |s| {
        s["world"].as_object_mut().unwrap().remove("settler");
    });
    case("world.city_center.food", |s| {
        s["world"]["city_center"]["food"] = json!("3");
    });
    case("world.city_center.prodution", |s| {
        s["world"]["city_center"]["prodution"] = json!(2);
    });
    case("world.map.tiles[0].yields.food", |s| {
        s["world"]["map"]["tiles"][0]["yields"]["food"] = json!(-1);
    });
    case("world.map.columns", |s| {
        s["world"]["map"]["columns"] = json!(0);
    });
    case("world.map.tiles[1].at", |s| {
        s["world"]["map"]["tiles"][1]["at"]["column"] = json!(7);
    });
    case("world.map.tiles[1].at", |s| {
        s["world"]["map"]["tiles"][1]["at"] = json!({ "column": 2, "row": 1 });
    });
    case("world.buildings[0].cost", |s| {
        s["world"]["buildings"][0]["cost"] = json!(0);
    });
    case("world.buildings[0].id", |s| {
        s["world"]["buildings"][0]["id"] = json!("");
    });
    case("world.buildings[1].id", |s| {
        s["world"]["buildings"][1]["id"] = json!("storehouse");
    });
    case("world.buildings[1].id", |s| {
        s["world"]["buildings"][1]["id"] = json!("missing");
    });
    case("world.sources[0]", |s| {
        s["world"]["sources"] = json!(["workshop"]);
    });
    case("world.settler.at", |s| {
        s["world"]["settler"]["at"]["row"] = json!(5);
    });
    case("steps[7].order.lock_citizen: missing field `tile`", |s| {
        s["steps"][7] = json!({ "order": { "lock_citizen": { "city": 1 } } });
    });

    for (index, (field, scenario)) in cases.iter().enumerate() {
        let text = scenario.to_string();
        assert_rejected(field, run_text(&format!("malformed-{index}"), &text));
    }
}

#[test]
fn trailing_text_is_malformed() {
    let output = run_text("trailing", &format!("{} []", fixture()));
    assert_rejected("trailing", output);
}
