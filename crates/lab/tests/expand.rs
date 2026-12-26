mod common;

use common::{assert_rejected, refusal, results, run_text};
use serde_json::{Value, json};
use sim::Content;

fn fixture() -> Value {
    serde_json::from_str(include_str!("../../../scenarios/expand.json")).unwrap()
}

fn tile(column: u16, row: u16) -> Value {
    json!({"column":column,"row":row})
}

fn found(id: u32) -> Value {
    json!({"order":{"found_city":{"settler":id}}})
}

fn research(goals: &[&str]) -> Value {
    json!({"order":{"set_research":{"queue":goals}}})
}

fn produce(item: &str) -> Value {
    json!({"order":{"set_production":{"city":1,"queue":[item]}}})
}

fn end() -> Value {
    json!({"order":"end_turn"})
}

fn observe() -> Value {
    json!("observe")
}

fn view(step: &Value) -> &Value {
    &step["outcome"]["observed"]
}

fn settled(step: &Value) -> &Value {
    &step["outcome"]["accepted"][1]["settled"]
}

#[test]
fn a_sixty_round_opening_trains_two_settlers_and_improves_both_kinds_of_land() {
    let run = results("expand", &fixture());
    for step in &run {
        assert!(step["outcome"]["refused"].is_null(), "{step}");
    }
    let at = |round: u32| {
        run.iter()
            .map(settled)
            .find(|s| s["round"] == round)
            .unwrap()
    };
    assert_eq!(run[6]["outcome"]["previewed"], *at(5));
    assert_eq!(at(5)["research"]["completed"], json!(["furrows"]));
    assert_eq!(at(5)["cities"][0]["claimed"], tile(3, 1));
    assert_eq!(at(5)["spawned"][0]["kind"], "worker");
    assert_eq!(at(7)["improved"][0]["improvement"], "farm");
    assert_eq!(at(8)["spawned"][0]["kind"], "worker");
    assert_eq!(at(13)["improved"][0]["improvement"], "mine");
    let last = view(run.last().unwrap());
    assert_eq!(last["round"], 60);
    assert_eq!(last["workers"], 2);
    assert_eq!(last["map"]["units"].as_array().unwrap().len(), 2);
    let cities = last["cities"].as_array().unwrap();
    let centers: Vec<_> = cities.iter().map(|city| &city["at"]).collect();
    assert_eq!(centers, [&tile(1, 1), &tile(5, 1), &tile(9, 1)]);
    assert_eq!(cities[1]["buildings"], json!(["workshop"]));
    let known = &last["research"]["known"];
    assert_eq!(known.as_array().unwrap().len(), 8);
    assert!(cities[0]["sources"].as_array().unwrap().contains(&json!({
        "source":"metal_casting", "resource":"production", "amount":{"flat":1}
    })));
    assert_eq!(last["research"]["science"], 9);
    for (i, city) in cities.iter().enumerate() {
        for hex in city["territory"].as_array().unwrap() {
            assert!(
                cities[..i]
                    .iter()
                    .all(|other| !other["territory"].as_array().unwrap().contains(hex))
            );
        }
    }
}

#[test]
fn changing_goals_preserves_science_and_overflow_and_fills_shared_prerequisites_once() {
    let mut s = fixture();
    s["world"]["city_center"]["science"] = json!(5);
    s["steps"] = json!([
        found(1),
        research(&["furrows"]),
        end(),
        research(&["stone_cutting"]),
        end(),
        research(&["furrows"]),
        end(),
        end(),
        end(),
        observe(),
        research(&["surveying", "stone_cutting"]),
        observe(),
        end(),
        observe(),
        research(&["missing"]),
        observe()
    ]);
    let run = results("research-switch", &s);
    let idle = &view(&run[9])["research"];
    assert_eq!(idle["known"], json!(["furrows"]));
    assert_eq!(idle["progress"], json!({"stone_cutting":5}));
    assert_eq!(idle["overflow"], 3);
    let resumed = &view(&run[11])["research"];
    assert_eq!(
        resumed["queue"],
        json!([
            "canals",
            "stone_cutting",
            "towpaths",
            "tallies",
            "metal_casting",
            "weights",
            "surveying"
        ])
    );
    assert_eq!(resumed["turns"], 6);
    assert_eq!(
        view(&run[13])["research"]["progress"],
        json!({"stone_cutting":5,"canals":8})
    );
    assert!(refusal(&run[14]).contains("missing"));
    assert_eq!(view(&run[13]), view(&run[15]));
}

#[test]
fn science_pays_across_multiple_goals_and_unlocks_real_buildings() {
    let mut s = fixture();
    s["world"]["city_center"]["science"] = json!(45);
    s["steps"] = json!([
        found(1),
        research(&["canals", "stone_cutting"]),
        produce("cistern"),
        end(),
        produce("cistern"),
        observe()
    ]);
    let run = results("research-excess", &s);
    assert!(refusal(&run[2]).contains("canals"));
    assert_eq!(
        settled(&run[3])["research"]["completed"],
        json!(["furrows", "canals"])
    );
    assert_eq!(
        view(&run[5])["research"]["progress"],
        json!({"stone_cutting":3})
    );
    assert_eq!(view(&run[5])["cities"][0]["queue"], json!(["cistern"]));
}

#[test]
fn no_science_stalls_and_only_known_discoveries_discount_the_city_cost() {
    let mut s = fixture();
    s["world"]["city_center"]["science"] = json!(0);
    s["world"]["rivals"] = json!([{"actor":2,"sources":["furrows"]}]);
    s["world"]["units"] = json!([
        {"id":2,"owner":1,"kind":"settler","at":tile(5,1)},
        {"id":2,"owner":2,"kind":"warrior","at":tile(3,1)}
    ]);
    s["steps"] = json!([
        found(1),
        research(&["furrows"]),
        observe(),
        found(2),
        end(),
        end(),
        observe()
    ]);
    let run = results("no-science", &s);
    assert_eq!(view(&run[2])["research"]["cost"], 11.52);
    let stalled = &view(&run[6])["research"];
    assert_eq!(stalled["cost"], 12.72);
    assert_eq!(stalled["stalled"], "no_science");
    assert_eq!(stalled["turns"], Value::Null);
    assert_eq!(stalled["known"], json!([]));
    s["world"]["rivals"][0]["sources"] = json!(["made_up"]);
    assert_rejected(
        "rivals[0].sources[0]",
        run_text("bad-contact", &s.to_string()),
    );
}

#[test]
fn training_charges_one_citizen_only_on_completion_and_spacing_refusals_keep_the_settler() {
    let mut s = fixture();
    s["world"]["city_center"] = json!({"food":26,"production":18});
    s["world"]["map"]["tiles"] = json!([]);
    s["steps"] = json!([
        found(1), produce("settler"), end(), end(), end(), produce("settler"),
        end(), end(), {"order":{"move":{"unit":2,"path":[tile(2,1),tile(3,1),tile(4,1)]}}},
        observe(),found(2),observe(),end(),{"order":{"move":{"unit":2,"path":[tile(5,1)]}}},found(2),observe()
    ]);
    let run = results("spacing", &s);
    assert!(refusal(&run[1]).contains("four"));
    assert_eq!(settled(&run[6])["cities"][0]["population"], 4);
    assert_eq!(settled(&run[7])["cities"][0]["population"], 3);
    assert!(refusal(&run[10]).contains("four"));
    assert_eq!(view(&run[9]), view(&run[11]));
    assert_eq!(view(&run[15])["cities"][1]["at"], tile(5, 1));
}

#[test]
fn a_settler_waiting_for_citizens_stays_queued_but_another_cannot_join_it() {
    let mut s = fixture();
    s["world"]["city_center"] = json!({"food":26,"production":18});
    s["world"]["map"]["tiles"] = json!([]);
    let queue = |items: &[&str]| json!({"order":{"set_production":{"city":1,"queue":items}}});
    s["steps"] = json!([
        found(1),
        end(),
        end(),
        end(),
        queue(&["settler", "settler"]),
        end(),
        end(),
        observe(),
        queue(&["settler", "settler"]),
        queue(&["worker", "settler"]),
        queue(&["worker"]),
        queue(&["worker", "settler"]),
        observe()
    ]);
    let run = results("waiting-settler", &s);
    let city = &view(&run[7])["cities"][0];
    assert_eq!(city["population"], 3);
    assert_eq!(city["queue"], json!(["settler"]));
    assert!(refusal(&run[8]).contains("four"));
    assert!(run[9]["outcome"]["refused"].is_null(), "{}", run[9]);
    assert!(refusal(&run[11]).contains("four"));
    assert_eq!(view(&run[12])["cities"][0]["queue"], json!(["worker"]));
}

#[test]
fn culture_and_gold_claim_only_contiguous_unowned_land_and_keep_change() {
    let mut s = fixture();
    s["world"]["city_center"] = json!({"gold":21,"culture":10});
    let buy = |at: Value| json!({"order":{"buy_tile":{"city":1,"tile":at}}});
    let lock = json!({"order":{"lock_citizen":{"city":1,"tile":tile(4,1)}}});
    s["steps"] = json!([
        found(1),
        buy(tile(4, 1)),
        buy(tile(3, 1)),
        end(),
        lock,
        buy(tile(4, 1)),
        observe(),
        buy(tile(4, 1)),
        lock,
        end(),
        observe()
    ]);
    let run = results("border", &s);
    assert!(refusal(&run[1]).contains("border"));
    assert!(refusal(&run[2]).contains("gold"));
    assert_eq!(settled(&run[3])["cities"][0]["claimed"], tile(3, 1));
    assert!(refusal(&run[4]).contains("own"));
    assert_eq!(view(&run[6])["gold"], 1);
    assert!(refusal(&run[7]).contains("border"));
    assert_eq!(
        view(&run[10])["cities"][0]["worked_tiles"],
        json!([tile(4, 1)])
    );
    assert_eq!(view(&run[10])["cities"][0]["culture_stored"], 12);
}

#[test]
fn a_worker_needs_technology_suitable_land_and_time_and_cannot_stack_with_a_settler() {
    let mut s = fixture();
    s["world"]["units"] = json!([{"id":2,"owner":1,"kind":"worker","at":tile(1,0)}]);
    let farm = json!({"order":{"improve":{"worker":2,"improvement":"farm"}}});
    let march = json!({"order":{"move":{"unit":2,"path":[tile(1,1)]}}});
    s["steps"] = json!([march,found(1),farm,research(&["furrows","stone_cutting"]),end(),end(),end(),end(),end(),end(),end(),end(),end(),
        {"order":{"improve":{"worker":2,"improvement":"mine"}}},farm,end(),march,observe(),end(),observe(),farm,march]);
    let run = results("worker-orders", &s);
    assert!(refusal(&run[0]).contains("occupied"));
    assert!(refusal(&run[2]).contains("furrows"));
    assert!(refusal(&run[13]).contains("terrain"));
    assert!(refusal(&run[16]).contains("movement"));
    assert_eq!(
        view(&run[17])["cities"][0]["output"]["food"],
        settled(&run[18])["cities"][0]["ledger"]["total"]["food"]
    );
    assert_eq!(
        view(&run[19])["cities"][0]["output"]["food"]
            .as_i64()
            .unwrap(),
        view(&run[17])["cities"][0]["output"]["food"]
            .as_i64()
            .unwrap()
            + 2
    );
    assert!(refusal(&run[20]).contains("improved"));
    assert_eq!(run[21]["outcome"]["accepted"][0]["moved"]["remaining"], 2);
}

#[test]
fn a_grant_waits_for_a_free_slot_without_becoming_a_living_worker_twice() {
    let mut s = fixture();
    s["world"]["map"] = json!({"columns":5,"rows":1,"tiles":[
        {"at":tile(2,0),"terrain":"mountain"}, {"at":tile(3,0),"terrain":"mountain"}
    ]});
    s["world"]["settler"]["at"] = tile(0, 0);
    s["world"]["units"] = json!([
        {"owner":1,"id":2,"kind":"worker","at":tile(1,0)},
        {"owner":1,"id":3,"kind":"settler","at":tile(4,0)}
    ]);
    s["world"]["city_center"] = json!({"food":2,"production":18});
    s["steps"] = json!([
        found(1),
        produce("worker"),
        end(),
        produce("workshop"),
        "preview_settlement",
        end(),
        observe(),
        found(3),
        "preview_settlement",
        end(),
        end(),
        observe()
    ]);
    let run = results("pending-grant", &s);
    assert_eq!(run[4]["outcome"]["previewed"], *settled(&run[5]));
    assert_eq!(view(&run[6])["workers"], 2);
    assert_eq!(view(&run[6])["pending"][0]["count"], 1);
    assert_eq!(run[8]["outcome"]["previewed"], *settled(&run[9]));
    assert_eq!(settled(&run[9])["spawned"][0]["at"], tile(4, 0));
    assert_eq!(view(&run[11])["workers"], 3);
    assert_eq!(view(&run[11])["pending"], json!([]));
}

#[test]
fn hidden_units_do_not_reserve_ids_or_change_projected_deliveries() {
    let mut s = fixture();
    s["world"]["rivals"] = json!([{"actor":2}]);
    s["steps"] = json!([
        found(1),
        produce("workshop"),
        end(),
        end(),
        end(),
        end(),
        end(),
        end(),
        "preview_settlement",
        end(),
        end(),
        observe()
    ]);
    let clear = results("clear-grant", &s);
    s["world"]["units"] = json!([{"owner":2,"id":2,"kind":"warrior","at":tile(9,1)}]);
    let hidden = results("hidden-grant", &s);
    assert_eq!(settled(&clear[10])["spawned"][0]["kind"], "worker");
    for i in [3, 5, 7, 10] {
        assert_eq!(settled(&clear[i]), settled(&hidden[i]));
    }
    assert_eq!(clear[8], hidden[8]);
    assert_eq!(clear[11], hidden[11]);
}

#[test]
fn orphaned_or_empty_buildings_are_not_usable_unlocks() {
    for effects in [
        json!([]),
        json!([{"kind":{"yield":"science"},"amount":{"flat":0}}]),
    ] {
        let mut data: Value =
            serde_json::from_str(include_str!("../../../content/rules.json")).unwrap();
        data["entries"]["cistern"]["effects"] = effects;
        let error = Content::load(&data.to_string()).unwrap_err();
        assert!(
            error.contains("cistern") && error.contains("effects"),
            "{error}"
        );
    }
    let mut data: Value =
        serde_json::from_str(include_str!("../../../content/rules.json")).unwrap();
    data["entries"]["unreachable"] = data["entries"]["cistern"].clone();
    let error = Content::load(&data.to_string()).unwrap_err();
    assert!(
        error.contains("unreachable") && error.contains("unlock"),
        "{error}"
    );
}

#[test]
fn broken_graphs_and_unusable_unlocks_name_the_source_before_play() {
    for (field, value, problem) in [
        (
            "/source/technology/prerequisites",
            json!(["surveying"]),
            "cycle",
        ),
        (
            "/source/technology/prerequisites",
            json!(["missing"]),
            "missing",
        ),
        (
            "/source/technology/prerequisites",
            json!(["workshop"]),
            "workshop",
        ),
        ("/effects", json!([]), "unlock"),
        ("/effects/0/kind/unlock", json!("lost"), "lost"),
    ] {
        let mut data: Value =
            serde_json::from_str(include_str!("../../../content/rules.json")).unwrap();
        *data["entries"]["furrows"].pointer_mut(field).unwrap() = value;
        let error = Content::load(&data.to_string()).unwrap_err();
        assert!(
            error.contains("furrows") && error.contains(problem),
            "{error}"
        );
    }
}

#[test]
fn a_process_turns_a_share_of_production_into_gold_until_real_work_replaces_it() {
    let mut s = fixture();
    s["world"]["city_center"] = json!({"food":2,"production":10,"gold":2});
    s["world"]["map"]["tiles"] = json!([]);
    let queue = |items: &[&str]| json!({"order":{"set_production":{"city":1,"queue":items}}});
    s["steps"] = json!([
        found(1),
        queue(&["day_labor", "storehouse"]),
        queue(&["storehouse", "day_labor"]),
        end(),
        end(),
        "preview_settlement",
        end(),
        end(),
        observe(),
        queue(&["workshop"]),
        end()
    ]);
    let run = results("process", &s);
    assert!(refusal(&run[1]).contains("last"));
    assert_eq!(settled(&run[4])["cities"][0]["completed"], "storehouse");
    assert_eq!(settled(&run[4])["gold"], 4);
    assert_eq!(run[5]["outcome"]["previewed"], *settled(&run[6]));
    for (step, gold) in [(6, 8.5), (7, 13.0)] {
        let accounts = settled(&run[step]);
        assert_eq!(accounts["gold"].as_f64(), Some(gold));
        assert_eq!(accounts["cities"][0]["production_lost"], 0);
        assert_eq!(accounts["cities"][0]["production_stored"], 4);
    }
    assert_eq!(
        run[7]["outcome"]["accepted"][0]["turn_ended"]["unresolved"],
        json!([])
    );
    let city = &view(&run[8])["cities"][0];
    assert_eq!(city["queue"], json!(["day_labor"]));
    assert_eq!(city["output"]["production"], 10);
    assert!(city["sources"].as_array().unwrap().contains(&json!({
        "source":"day_labor", "resource":"gold", "amount":{"percent":25}, "from":"production"
    })));
    assert_eq!(settled(&run[10])["gold"], 15);
    assert_eq!(settled(&run[10])["cities"][0]["completed"], "workshop");
    assert_eq!(settled(&run[10])["cities"][0]["production_stored"], 2);
}

#[test]
fn a_process_can_only_turn_production_into_another_yield() {
    for (effects, field) in [
        (json!([]), "effects"),
        (
            json!([{"kind":{"yield":"production"},"amount":{"percent":25}}]),
            "effects[0]",
        ),
        (
            json!([{"kind":{"yield":"gold"},"amount":{"flat":2}}]),
            "effects[0]",
        ),
        (
            json!([{"kind":{"grant":"worker"},"amount":{"flat":1}}]),
            "effects[0]",
        ),
    ] {
        let mut data: Value =
            serde_json::from_str(include_str!("../../../content/rules.json")).unwrap();
        data["entries"]["day_labor"] = json!({"source":"process","effects":effects});
        let error = Content::load(&data.to_string()).unwrap_err();
        assert!(
            error.contains("day_labor") && error.contains(field) && error.contains("process"),
            "{error}"
        );
    }
}

#[test]
fn science_without_a_goal_is_an_unresolved_decision_until_nothing_is_left_to_learn() {
    let decisions = |science: u32, known: Value, orders: Vec<Value>| {
        let mut s = fixture();
        s["world"]["city_center"]["science"] = json!(science);
        s["world"]["sources"] = known;
        let mut steps = vec![found(1)];
        steps.extend(orders);
        steps.push(end());
        let last = steps.len() - 1;
        s["steps"] = json!(steps);
        let run = results("idle-research", &s);
        let unresolved = &run[last]["outcome"]["accepted"][0]["turn_ended"]["unresolved"];
        unresolved
            .as_array()
            .unwrap()
            .contains(&json!("idle_research"))
    };
    let all = json!([
        "furrows",
        "stone_cutting",
        "canals",
        "tallies",
        "metal_casting",
        "weights",
        "towpaths",
        "surveying"
    ]);
    assert!(decisions(3, json!([]), vec![]));
    assert!(!decisions(3, json!([]), vec![research(&["canals"])]));
    assert!(!decisions(0, json!([]), vec![]));
    assert!(!decisions(3, all, vec![]));
}
