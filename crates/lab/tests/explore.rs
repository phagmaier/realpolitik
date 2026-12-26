#[allow(dead_code)]
mod common;

use std::path::Path;

use common::{assert_rejected, parse_results, refusal, results, run_lab, run_text};
use serde_json::{Value, json};

fn fixture() -> Value {
    serde_json::from_str(include_str!("../../../scenarios/explore.json")).unwrap()
}

fn open_row(steps: Vec<Value>) -> Value {
    let mut scenario = fixture();
    scenario["world"]["units"].as_array_mut().unwrap().pop();
    scenario["world"]["rivals"] = json!([]);
    scenario["steps"] = Value::Array(steps);
    scenario
}

fn hex(column: u16, row: u16) -> Value {
    json!({"column":column, "row":row})
}

fn march(unit: u32, columns: &[u16]) -> Value {
    let path: Vec<_> = columns.iter().map(|&column| hex(column, 0)).collect();
    json!({"order":{"move":{"unit":unit, "path":path}}})
}

fn map(result: &Value) -> &Value {
    &result["outcome"]["observed"]["map"]
}

fn moved(result: &Value) -> &Value {
    &result["outcome"]["accepted"][0]["moved"]
}

#[test]
fn a_surprise_warrior_stops_the_scout_at_the_last_legal_hex() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/explore.json");
    let run = parse_results(run_lab(&path));
    assert_eq!(map(&run[0])["contacts"], json!([]));
    assert_eq!(
        map(&run[0])["visible"],
        json!([hex(0, 0), hex(1, 0), hex(2, 0)])
    );
    assert_eq!(
        run[1]["outcome"]["reachable"],
        json!([
            {"at":hex(1,0),"cost":1,"uncertain":false},
            {"at":hex(2,0),"cost":2,"uncertain":false},
            {"at":hex(3,0),"cost":3,"uncertain":true},
            {"at":hex(4,0),"cost":4,"uncertain":true}
        ])
    );
    assert_eq!(
        run[2]["outcome"]["previewed_move"],
        run[1]["outcome"]["reachable"][3]
    );
    assert_eq!(
        moved(&run[3]),
        &json!({
            "unit":2,"at":hex(2,0),"spent":2,"remaining":2,"stopped_before":hex(3,0)
        })
    );
    assert_eq!(
        map(&run[4])["contacts"],
        json!([fixture()["world"]["units"][1]])
    );
    assert_eq!(map(&run[4])["units"][1]["movement"], 2);
    assert_eq!(
        map(&run[4])["tiles"].as_array().unwrap().last().unwrap()["tile"]["at"],
        hex(4, 0)
    );
    assert!(refusal(&run[5]).contains("occupied"));
    assert_eq!(map(&run[6]), map(&run[4]));
}

#[test]
fn concealed_units_cannot_affect_any_query_or_refusal() {
    let mut hidden = fixture();
    hidden["steps"].as_array_mut().unwrap().splice(
        3..,
        [
            json!("preview_settlement"),
            march(3, &[2]),
            json!({"reachable":{"unit":3}}),
            json!({"preview_move":{"unit":3,"path":[hex(2,0)]}}),
            json!({"order":{"found_city":{"settler":3}}}),
            march(2, &[1, 2, 3, 4, 5]),
            march(2, &[1, 3]),
            march(2, &[8]),
            march(2, &[]),
            json!("observe"),
            march(2, &[1, 2, 3, 4]),
        ],
    );
    let mut clear = hidden.clone();
    clear["world"]["units"].as_array_mut().unwrap().pop();
    let a = results("concealed", &hidden);
    let b = results("clear", &clear);
    let last = a.len() - 1;
    assert_eq!(a[..last], b[..last]);
    for step in &a[4..last - 1] {
        assert!(!refusal(step).is_empty());
    }
    assert_eq!(a[0], a[last - 1]);
    assert_eq!(moved(&a[last])["at"], hex(2, 0));
    assert_eq!(moved(&b[last])["at"], hex(4, 0));
}

#[test]
fn terrain_and_both_river_directions_cost_movement_again_after_refresh() {
    let mut scenario = open_row(vec![
        json!({"reachable":{"unit":2}}),
        march(2, &[1, 2]),
        march(2, &[1]),
        json!({"order":"end_turn"}),
        march(2, &[1, 0]),
    ]);
    scenario["world"]["map"]["tiles"] = json!([
        {"at":hex(0,0),"terrain":"woodland"}, {"at":hex(2,0),"terrain":"hill"}
    ]);
    scenario["world"]["map"]["rivers"] = json!([[hex(2, 0), hex(1, 0)]]);
    let run = results("river", &scenario);
    assert_eq!(
        run[0]["outcome"]["reachable"],
        json!([
            {"at":hex(1,0),"cost":1,"uncertain":false},
            {"at":hex(2,0),"cost":4,"uncertain":false}
        ])
    );
    for i in [1, 4] {
        assert_eq!(moved(&run[i])["spent"], 4);
        assert_eq!(moved(&run[i])["remaining"], 0);
    }
    assert!(refusal(&run[2]).contains("movement"));
    assert_eq!(moved(&run[4])["at"], hex(0, 0));
}

#[test]
fn newly_seen_terrain_can_stop_an_accepted_path_but_not_change_its_preview() {
    let mut scenario = open_row(vec![
        json!("observe"),
        json!({"reachable":{"unit":2}}),
        march(2, &[1, 2, 3, 4]),
        json!("observe"),
        march(2, &[3]),
        march(2, &[1, 0]),
    ]);
    let flat = results("flat", &scenario);
    for terrain in ["mountain", "coast", "hill"] {
        scenario["world"]["map"]["tiles"] = json!([{"at":hex(3,0),"terrain":terrain}]);
        scenario["world"]["map"]["rivers"] = json!([[hex(2, 0), hex(3, 0)]]);
        let run = results(&format!("approach-{terrain}"), &scenario);
        assert_eq!(run[..2], flat[..2]);
        assert_eq!(moved(&run[2])["at"], hex(2, 0));
        assert_eq!(map(&run[3])["rivers"], json!([[hex(2, 0), hex(3, 0)]]));
        assert!(refusal(&run[4]).contains(if terrain == "hill" {
            "movement"
        } else {
            "impassable"
        }));
        assert_eq!(moved(&run[5])["at"], hex(0, 0));
    }
}

#[test]
fn an_affordable_new_hill_costs_its_full_price_before_the_next_step() {
    let mut scenario = open_row(vec![fixture()["steps"][2].clone(), march(2, &[1, 2, 3, 4])]);
    scenario["world"]["map"]["tiles"] = json!([{"at":hex(3,0),"terrain":"hill"}]);
    let run = results("approach-affordable-hill", &scenario);
    assert_eq!(
        run[0]["outcome"]["previewed_move"],
        json!({"at":hex(4,0),"cost":4,"uncertain":true})
    );
    assert_eq!(
        moved(&run[1]),
        &json!({"unit":2,"at":hex(3,0),"spent":4,"remaining":0,"stopped_before":hex(4,0)})
    );
}

#[test]
fn sight_includes_intermediate_steps_but_memory_does_not_track_units() {
    let mut scenario = fixture();
    scenario["world"]["map"]["rows"] = json!(3);
    scenario["world"]["settler"]["at"] = hex(0, 2);
    scenario["world"]["units"][0]["at"] = hex(0, 2);
    scenario["world"]["units"][1]["at"] = hex(0, 0);
    scenario["world"]["map"]["tiles"] = json!([
        {"at":hex(2,0),"terrain":"hill","yields":{"production":2},"improvement":"mine"}
    ]);
    scenario["steps"] = json!([
        "observe", {"order":{"move":{"unit":2,"path":[hex(1,2),hex(2,2),hex(3,2),hex(4,2)]}}},
        {"order":"end_turn"}, {"order":"end_turn"}, "observe"
    ]);
    let run = results("memory", &scenario);
    assert_eq!(map(&run[0])["contacts"][0]["id"], 3);
    for i in [0, 4] {
        assert!(
            !map(&run[i])["visible"]
                .as_array()
                .unwrap()
                .contains(&hex(2, 0))
        );
    }
    assert_eq!(map(&run[4])["contacts"], json!([]));
    assert!(map(&run[4])["tiles"].as_array().unwrap().contains(&json!({
        "tile":{"at":hex(2,0),"terrain":"hill","yields":{"food":0,"production":2,"gold":0,"science":0,"culture":0},"improvement":"mine"},
        "last_seen":1
    })));
    assert_eq!(run[4]["outcome"]["observed"]["round"], 2);
}

#[test]
fn returning_through_fog_prices_the_remembered_hill_not_the_departed_contact() {
    let mut scenario = fixture();
    scenario["world"]["settler"]["at"] = hex(7, 0);
    scenario["world"]["units"][0]["at"] = hex(1, 0);
    scenario["world"]["units"][1]["at"] = hex(0, 0);
    scenario["world"]["map"]["tiles"] = json!([{"at":hex(0,0),"terrain":"hill"}]);
    scenario["steps"] = json!([
        "observe", march(2, &[2,3]), {"order":"end_turn"}, {"order":"end_turn"}, "observe",
        {"preview_move":{"unit":2,"path":[hex(2,0),hex(1,0),hex(0,0)]}},
        march(2, &[2,1,0])
    ]);
    let run = results("return", &scenario);
    assert_eq!(map(&run[0])["contacts"][0]["id"], 3);
    assert_eq!(map(&run[4])["contacts"], json!([]));
    assert_eq!(
        run[5]["outcome"]["previewed_move"],
        json!({"at":hex(0,0),"cost":4,"uncertain":true})
    );
    assert_eq!(moved(&run[6])["at"], hex(1, 0));
    assert_eq!(moved(&run[6])["remaining"], 2);
}

#[test]
fn rough_cover_needs_one_clear_sight_line_and_reach_uses_the_cheapest_route() {
    let mut scenario = open_row(vec![json!("observe"), json!({"reachable":{"unit":2}})]);
    scenario["world"]["map"]["rows"] = json!(3);
    scenario["world"]["map"]["tiles"] = json!([{"at":hex(1,0),"terrain":"woodland"}]);
    scenario["world"]["map"]["rivers"] = json!([[hex(0, 0), hex(1, 0)]]);
    let clear = results("sight-line", &scenario);
    let visible = map(&clear[0])["visible"].as_array().unwrap();
    assert!(!visible.contains(&hex(2, 0)));
    assert!(visible.contains(&hex(1, 1)));
    let reach = clear[1]["outcome"]["reachable"].as_array().unwrap();
    assert!(reach.contains(&json!({"at":hex(1,1),"cost":2,"uncertain":false})));
    scenario["world"]["map"]["tiles"]
        .as_array_mut()
        .unwrap()
        .push(json!({"at":hex(0,1),"terrain":"mountain"}));
    let blocked = results("blocked-sight", &scenario);
    assert!(
        !map(&blocked[0])["visible"]
            .as_array()
            .unwrap()
            .contains(&hex(1, 1))
    );
}

#[test]
fn a_visible_route_wins_a_cost_tie_with_a_route_through_fog() {
    let mut scenario = open_row(vec![
        json!({"preview_move":{"unit":2,"path":[hex(1,0),hex(2,0),hex(3,0)]}}),
        json!({"preview_move":{"unit":2,"path":[hex(0,1),hex(1,1),hex(2,1),hex(3,0)]}}),
        json!({"reachable":{"unit":2}}),
    ]);
    scenario["world"]["map"]["rows"] = json!(2);
    scenario["world"]["map"]["tiles"] = json!([{"at":hex(1,0),"terrain":"woodland"}]);
    scenario["world"]["settler"]["at"] = hex(3, 1);
    let run = results("equal-routes", &scenario);
    let visible = json!({"at":hex(3,0),"cost":4,"uncertain":false});
    assert_eq!(
        run[0]["outcome"]["previewed_move"],
        json!({"at":hex(3,0),"cost":4,"uncertain":true})
    );
    assert_eq!(run[1]["outcome"]["previewed_move"], visible);
    assert!(
        run[2]["outcome"]["reachable"]
            .as_array()
            .unwrap()
            .contains(&visible)
    );
}

#[test]
fn a_friendly_escort_can_share_a_hex_but_not_a_combat_slot() {
    let mut scenario = fixture();
    scenario["world"]["actor"] = json!(2);
    scenario["world"]["rivals"] = json!([]);
    scenario["world"]["units"][0]["owner"] = json!(2);
    scenario["world"]["units"][1]["at"] = hex(2, 0);
    scenario["steps"] = json!([
        "observe", march(2, &[1,2]), "observe", march(1, &[1,2]),
        {"order":{"found_city":{"settler":1}}}, "observe", march(1,&[3])
    ]);
    let run = results("escort", &scenario);
    assert!(refusal(&run[1]).contains("occupied"));
    assert_eq!(run[0], run[2]);
    assert_eq!(moved(&run[3])["at"], hex(2, 0));
    assert_eq!(run[5]["outcome"]["observed"]["cities"][0]["at"], hex(2, 0));
    assert!(
        map(&run[5])["visible"]
            .as_array()
            .unwrap()
            .contains(&hex(5, 0))
    );
    assert!(refusal(&run[6]).contains("unit 1"));
}

#[test]
fn illegal_starts_and_rivers_name_the_bad_field_before_play() {
    for (index, (field, at, owner, id)) in [
        ("units[1].at", 0, 1, 3),
        ("units[1].at", 0, 2, 3),
        ("units[1].at", 8, 2, 3),
        ("units[1].id", 3, 1, 1),
        ("units[1].owner", 3, 9, 1),
    ]
    .into_iter()
    .enumerate()
    {
        let mut scenario = fixture();
        scenario["world"]["units"][1] =
            json!({"id":id,"owner":owner,"at":hex(at,0),"kind":"warrior"});
        assert_rejected(
            field,
            run_text(&format!("unit-{index}"), &scenario.to_string()),
        );
    }
    for (index, edge) in [
        [hex(0, 0), hex(2, 0)],
        [hex(1, 0), hex(0, 0)],
        [hex(7, 0), hex(8, 0)],
    ]
    .into_iter()
    .enumerate()
    {
        let mut scenario = fixture();
        scenario["world"]["map"]["rivers"] = json!([[hex(0, 0), hex(1, 0)], edge]);
        assert_rejected(
            "map.rivers[1]",
            run_text(&format!("edge-{index}"), &scenario.to_string()),
        );
    }
    let mut scenario = fixture();
    scenario["world"]["map"]["tiles"] = json!([{"at":hex(0,0),"terrain":"coast"}]);
    assert_rejected(
        "settler.at",
        run_text("coastal-start", &scenario.to_string()),
    );
}

#[test]
fn a_foreign_city_shows_only_once_seen_and_stays_on_the_map_afterwards() {
    let mut scenario = open_row(Vec::new());
    scenario["world"]["map"]["columns"] = json!(12);
    scenario["world"]["map"]["tiles"] = json!([]);
    scenario["world"]["settler"]["at"] = hex(0, 0);
    scenario["world"]["rivals"] = json!([{"actor":2}]);
    scenario["world"]["units"] = json!([
        {"id":2,"owner":1,"kind":"scout","at":hex(5,0)},
        {"id":1,"owner":2,"kind":"settler","at":hex(9,0)}
    ]);
    let end = json!({"order":"end_turn"});
    let found = json!({"order":{"found_city":{"settler":1}}});
    let back = json!({"order":{"move":{"unit":2,"path":[hex(6,0),hex(5,0),hex(4,0)]}}});
    scenario["steps"] = json!([
        end,
        found,
        end,
        march(2, &[6]),
        "observe",
        march(2, &[7]),
        "observe",
        end,
        end,
        back,
        "observe"
    ]);
    let run = results("foreign-city", &scenario);
    let centers = |step: usize| -> Vec<Value> {
        let tiles = map(&run[step])["tiles"].as_array().unwrap().iter();
        tiles
            .filter(|seen| seen["foreign_city"] == "Tyre")
            .map(|seen| seen["tile"]["at"].clone())
            .collect()
    };
    assert_eq!(map(&run[4])["borders"], json!([[hex(8, 0), 2]]));
    assert_eq!(centers(4), Vec::<Value>::new());
    assert_eq!(centers(6), [hex(9, 0)]);
    let visible = map(&run[10])["visible"].as_array().unwrap();
    assert!(!visible.contains(&hex(9, 0)));
    assert_eq!(centers(10), [hex(9, 0)]);
}
